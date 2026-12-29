import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type {
  AckControl,
  AttemptCompletion,
  AttemptScope as IAttemptScope,
  RefuseControl,
  SessionDefinition
} from '../../index.js';
import { ScheduledCompletion } from '../completion.js';

export interface AttemptAccess {
  readonly hasCapacity: boolean;
  requestCapacity(): void;
  createRandomBytes(): Uint8Array;
  defer(task: () => void): void;
  /** Returns false without capacity, or if the capacity check ended or replaced the attempt. */
  tryCommitSession(attempt: AttemptScope, ack: AckControl, session: SessionDefinition): boolean;
  finishAttempt(refuse: RefuseControl): void;
}

export class AttemptScope implements IAttemptScope {
  readonly openId: number;
  #access: AttemptAccess | undefined;
  #completion: ScheduledCompletion<unknown> | undefined;

  constructor(access: AttemptAccess, openId: number) {
    this.#access = access;
    this.openId = openId;
  }

  get isCurrent(): boolean {
    return this.#access !== undefined;
  }

  get hasPendingDecision(): boolean {
    return this.#completion?.isCurrent ?? false;
  }

  get hasCapacity(): boolean {
    const access = this.#access;

    // The driver can end the attempt while it reports its capacity.
    return access !== undefined && access.hasCapacity && this.isCurrent;
  }

  requestCapacity(): void {
    this.#access?.requestCapacity();
  }

  createRandomBytes(): Uint8Array {
    const bytes = this.#access?.createRandomBytes();

    // The entropy source can end the attempt.
    if (bytes === undefined || !this.isCurrent) throw ChannelError.createChannelEnd(ErrorCode.ClosedChannel);

    return bytes;
  }

  createCompletion<T>(onComplete: (outcome: T) => void): AttemptCompletion<T> | undefined {
    const access = this.#access;

    if (access === undefined) return undefined;
    this.#completion?.revoke();

    const completion = new ScheduledCompletion(onComplete, (task) => access.defer(task));

    this.#completion = completion as ScheduledCompletion<unknown>;

    return completion;
  }

  tryInstall(ack: AckControl, session: SessionDefinition): boolean {
    if (ack.id !== this.openId || session.openId !== this.openId) return false;

    return this.#access?.tryCommitSession(this, ack, session) ?? false;
  }

  finish(refuse: RefuseControl): boolean {
    const access = this.#access;

    if (access === undefined || refuse.id !== this.openId) return false;
    access.finishAttempt(refuse);

    return true;
  }

  revoke(): void {
    this.#access = undefined;
    this.#completion?.revoke();
    this.#completion = undefined;
  }
}
