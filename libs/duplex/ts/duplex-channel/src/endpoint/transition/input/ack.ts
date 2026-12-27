import type { AckScope as IAckScope, SessionDefinition } from '../../index.js';
import type { ConnectionClosure } from '../../../connection/state.js';

export interface AckAccess {
  isCurrentAck(scope: AckScope): boolean;
  initSession(session: SessionDefinition, connection: number): void;
  closeHandshake(state: ConnectionClosure, connection: number): void;
}

export class AckScope implements IAckScope {
  readonly #connection: number;
  #access: AckAccess | undefined;

  constructor(access: AckAccess, connection: number) {
    this.#access = access;
    this.#connection = connection;
  }

  /** False while a codec receives a nested Ack, which has its own scope. */
  get isCurrent(): boolean {
    return this.#access?.isCurrentAck(this) ?? false;
  }

  install(session: SessionDefinition): boolean {
    const access = this.#consumeAccess();

    if (access === undefined) return false;
    access.initSession(session, this.#connection);

    return true;
  }

  close(state: ConnectionClosure): boolean {
    const access = this.#consumeAccess();

    if (access === undefined) return false;
    access.closeHandshake(state, this.#connection);

    return true;
  }

  revoke(): void {
    this.#access = undefined;
  }

  #consumeAccess(): AckAccess | undefined {
    if (!this.isCurrent) return undefined;

    const access = this.#access;

    this.#access = undefined;

    return access;
  }
}
