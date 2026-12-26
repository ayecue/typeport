import { ErrorCode, type SecurityLevel } from '@typeport/duplex-core';
import type { RecordCapacity } from '../driver/contract.js';

import { ReceiveOutcomeKind, type ReceiveOutcome, type RecordSecurity, type SecurityFactory } from './contract.js';

const SECURITY_LEVEL_ORDER: readonly (SecurityLevel | undefined)[] = [undefined, 'encrypted', 'authenticated'];
const FAILURE: ReceiveOutcome = { kind: ReceiveOutcomeKind.Failure };

export type HandshakeStart = { readonly ok: true; readonly message: Uint8Array | undefined } | { readonly ok: false };

export class TransportSecurity {
  static readonly NONE = new TransportSecurity(undefined, undefined, false, 0, false);
  static readonly FAILED = new TransportSecurity(undefined, undefined, false, 0, true);

  readonly #factory: SecurityFactory | undefined;
  #session: RecordSecurity | undefined;
  readonly #level: SecurityLevel | undefined;
  readonly #signsBatches: boolean;
  readonly #batchOverhead: number;
  #hasFailed: boolean;

  private constructor(
    factory: SecurityFactory | undefined,
    level: SecurityLevel | undefined,
    signsBatches: boolean,
    batchOverhead: number,
    hasFailed = false
  ) {
    this.#factory = factory;
    this.#level = level;
    this.#signsBatches = signsBatches;
    this.#batchOverhead = batchOverhead;
    this.#hasFailed = hasFailed;
  }

  static create(factory: SecurityFactory | undefined): TransportSecurity {
    if (factory === undefined) return TransportSecurity.NONE;
    try {
      const { level, signsBatches, batchOverhead } = factory;

      if ((level !== 'encrypted' && level !== 'authenticated') || typeof signsBatches !== 'boolean')
        return TransportSecurity.FAILED;
      if (!Number.isSafeInteger(batchOverhead) || batchOverhead < 0) return TransportSecurity.FAILED;

      return new TransportSecurity(factory, level, signsBatches, batchOverhead);
    } catch {
      return TransportSecurity.FAILED;
    }
  }

  get hasFailed(): boolean {
    return this.#hasFailed;
  }

  get hasSecureSession(): boolean {
    return this.#hasFailed || this.#factory !== undefined;
  }

  canSend(disconnect: (reason: ErrorCode, category: 'security') => void): boolean {
    if (this.#hasFailed) return false;
    if (this.#session === undefined) return this.#factory === undefined;
    try {
      const ready = this.#session.isReady;

      if (typeof ready === 'boolean') return ready;
    } catch {
      // A broken session cannot resume the handshake.
    }

    this.#hasFailed = true;
    disconnect(ErrorCode.Insecure, 'security');

    return false;
  }

  matchesSecurity(level: SecurityLevel | undefined, requiresSignature: boolean): boolean {
    if (this.#hasFailed) return false;

    const currentLevel = SECURITY_LEVEL_ORDER.indexOf(this.#level);
    const requiredLevel = SECURITY_LEVEL_ORDER.indexOf(level);

    if (currentLevel < 0 || requiredLevel < 0) return false;

    return currentLevel >= requiredLevel && (!requiresSignature || this.#signsBatches);
  }

  reserveOverhead(capacity: RecordCapacity): RecordCapacity {
    if (this.#batchOverhead === 0) return capacity;

    return { available: capacity.available - this.#batchOverhead, limit: capacity.limit - this.#batchOverhead };
  }

  startHandshake(): HandshakeStart {
    if (this.#hasFailed) return { ok: false };
    if (this.#factory === undefined) return { ok: true, message: undefined };
    try {
      const session = this.#factory.createSession();

      if (!TransportSecurity.#isRecordSecurity(session)) {
        this.#hasFailed = true;

        return { ok: false };
      }

      this.#session = session;

      const message = session.startHandshake();

      if (message === undefined || message instanceof Uint8Array) return { ok: true, message };
    } catch {
      // Fail closed below.
    }

    this.#hasFailed = true;

    return { ok: false };
  }

  seal(batch: Uint8Array): Uint8Array | undefined {
    if (this.#hasFailed) return undefined;
    if (this.#session === undefined) return this.#factory === undefined ? batch : undefined;
    try {
      const sealed = this.#session.seal(batch);

      if (sealed instanceof Uint8Array) return sealed;
    } catch {
      // Fail closed below.
    }

    this.#hasFailed = true;

    return undefined;
  }

  unseal(bytes: Uint8Array): ReceiveOutcome {
    if (this.#hasFailed || this.#session === undefined) return FAILURE;
    try {
      const outcome = this.#session.unseal(bytes);

      if (TransportSecurity.#isValidOutcome(outcome)) {
        if (outcome.kind === ReceiveOutcomeKind.Failure) this.#hasFailed = true;

        return outcome;
      }
    } catch {
      // Fail closed below.
    }

    this.#hasFailed = true;

    return FAILURE;
  }

  static #isRecordSecurity(value: unknown): value is RecordSecurity {
    if (typeof value !== 'object' || value === null) return false;

    const candidate = value as Partial<RecordSecurity>;

    return (
      typeof candidate.startHandshake === 'function' &&
      typeof candidate.seal === 'function' &&
      typeof candidate.unseal === 'function'
    );
  }

  static #isValidOutcome(outcome: unknown): outcome is ReceiveOutcome {
    if (typeof outcome !== 'object' || outcome === null) return false;

    const candidate = outcome as Partial<ReceiveOutcome>;

    switch (candidate.kind) {
      case ReceiveOutcomeKind.Batch:
        return candidate.batch instanceof Uint8Array;
      case ReceiveOutcomeKind.Reply:
        return candidate.reply instanceof Uint8Array;
      case ReceiveOutcomeKind.NoOutput:
      case ReceiveOutcomeKind.Failure:
        return true;
      default:
        return false;
    }
  }
}
