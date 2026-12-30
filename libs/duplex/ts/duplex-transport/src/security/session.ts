import { FailureCategory } from '../monitoring/events.js';
import { CORE, ErrorCode, SecurityLevel } from '@typeport/duplex-core';
import type { RecordCapacity } from '../driver/contract.js';

import { ReceiveOutcomeKind, type ReceiveOutcome, type RecordSecurity, type SecurityFactory } from './contract.js';

const SECURITY_LEVEL_ORDER: readonly (SecurityLevel | undefined)[] = [
  undefined,
  SecurityLevel.Encrypted,
  SecurityLevel.Authenticated
];
const NO_SLICES = 0;
const DEFAULT_FAILURE: ReceiveOutcome = { kind: ReceiveOutcomeKind.Failure };

export enum HandshakeStartKind {
  Success,
  Failure
}

export type HandshakeStart =
  | { readonly kind: HandshakeStartKind.Success; readonly message: Uint8Array | undefined }
  | { readonly kind: HandshakeStartKind.Failure };

export class TransportSecurity {
  static readonly NONE = new TransportSecurity(undefined, undefined, false, 0, false);
  static readonly FAILURE = new TransportSecurity(undefined, undefined, false, 0, true);

  readonly #factory: SecurityFactory | undefined;
  #session: RecordSecurity | undefined;
  readonly #level: SecurityLevel | undefined;
  readonly #signsBatches: boolean;
  readonly #batchOverhead: number;
  #hasFailed: boolean;
  #peerCore: number | undefined;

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

      if (
        (level !== SecurityLevel.Encrypted && level !== SecurityLevel.Authenticated) ||
        typeof signsBatches !== 'boolean'
      )
        return TransportSecurity.FAILURE;
      if (!Number.isSafeInteger(batchOverhead) || batchOverhead < 0) return TransportSecurity.FAILURE;

      return new TransportSecurity(factory, level, signsBatches, batchOverhead);
    } catch {
      return TransportSecurity.FAILURE;
    }
  }

  get hasFailed(): boolean {
    return this.#hasFailed;
  }

  /** Not authenticated: use it only to report the failure. */
  get peerCore(): number | undefined {
    return this.#peerCore;
  }

  get failureReason(): ErrorCode {
    return this.#peerCore === undefined ? ErrorCode.Insecure : ErrorCode.VersionMismatch;
  }

  get hasSecureSession(): boolean {
    return this.#hasFailed || this.#factory !== undefined;
  }

  canSend(disconnect: (reason: ErrorCode, category: FailureCategory.Security) => void): boolean {
    if (this.#hasFailed) return false;
    if (this.#session === undefined) return this.#factory === undefined;
    try {
      const ready = this.#session.isReady;

      if (typeof ready === 'boolean') return ready;
    } catch {
      // A broken session cannot resume the handshake.
    }

    this.#hasFailed = true;
    disconnect(ErrorCode.Insecure, FailureCategory.Security);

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
    if (this.#hasFailed) return { kind: HandshakeStartKind.Failure };
    if (this.#factory === undefined) return { kind: HandshakeStartKind.Success, message: undefined };
    try {
      const session = this.#factory.createSession();

      if (!TransportSecurity.#isRecordSecurity(session)) {
        this.#hasFailed = true;

        return { kind: HandshakeStartKind.Failure };
      }

      this.#session = session;

      const message = session.startHandshake();

      if (message === undefined || message instanceof Uint8Array) return { kind: HandshakeStartKind.Success, message };
    } catch {
      // Fail closed below.
    }

    this.#hasFailed = true;

    return { kind: HandshakeStartKind.Failure };
  }

  seal(batch: Uint8Array): Uint8Array | undefined {
    if (this.#hasFailed) return undefined;
    if (this.#session === undefined) return this.#factory === undefined ? batch : undefined;
    try {
      const sealResult = this.#session.seal(batch);

      if (sealResult instanceof Uint8Array) return sealResult;
    } catch {
      // Fail closed below.
    }

    this.#hasFailed = true;

    return undefined;
  }

  unseal(bytes: Uint8Array): ReceiveOutcome {
    if (this.#hasFailed || this.#session === undefined) return DEFAULT_FAILURE;
    try {
      const outcome = this.#session.unseal(bytes);

      if (TransportSecurity.#isValidOutcome(outcome)) {
        if (outcome.kind === ReceiveOutcomeKind.Failure) this.#recordFailure(bytes);

        return outcome;
      }
    } catch {
      // Fail closed below.
    }

    this.#recordFailure(bytes);

    return DEFAULT_FAILURE;
  }

  #recordFailure([core, slices]: Uint8Array): void {
    this.#hasFailed = true;
    // Core major 0 is not a valid version.
    if (slices !== NO_SLICES || core === 0 || core === CORE.major) return;
    this.#peerCore = core;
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
