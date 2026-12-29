import { ErrorCode, HandshakeValue } from '@typeport/duplex-core';
import type { PayloadCodec } from '@typeport/duplex-channel';
import { FrameKind, HandshakePayload, NO_BYTES, type AttemptScope } from '@typeport/duplex-channel/endpoint';
import type { HandshakeCandidate, PreparedAck } from '../handshake/candidate.js';
import type { RefusalFactory } from '../listener/refusal.js';
import { ConnectionIdentity } from '../handshake/identity.js';
import { HandshakeDecision, HandshakeOutcomeKind, type HandshakeOutcome } from '../handshake/decision.js';

/**
 * The single attempt to accept an Open. The attempt remains current while its handler decides and while it awaits
 * capacity, so the handler, the codec and the entropy source each run once.
 */
export class HandshakeAcceptance {
  readonly #payload: HandshakePayload;
  readonly #codec: PayloadCodec;
  readonly #refusals: RefusalFactory;
  #candidate: HandshakeCandidate | undefined;
  #attempt: AttemptScope | undefined;
  #outcome: HandshakeOutcome | undefined;
  #preparedAck: PreparedAck | undefined;

  constructor(payload: HandshakePayload, codec: PayloadCodec, refusals: RefusalFactory) {
    this.#payload = payload;
    this.#codec = codec;
    this.#refusals = refusals;
  }

  get candidate(): HandshakeCandidate | undefined {
    return this.#candidate;
  }

  /** Whether a decision or its Ack awaits capacity. */
  get isBlocked(): boolean {
    return this.#outcome !== undefined || this.#preparedAck !== undefined;
  }

  get preparedAck(): PreparedAck | undefined {
    return this.#preparedAck;
  }

  begin(candidate: HandshakeCandidate): void {
    this.clear();
    this.#candidate = candidate;
  }

  /** The Open ID alone can't identify an attempt, since a peer can reuse it. */
  isCurrent(candidate: HandshakeCandidate): boolean {
    return this.#candidate === candidate;
  }

  storeAttempt(attempt: AttemptScope): void {
    this.#attempt = attempt;
  }

  resumeOutput(): void {
    const candidate = this.#candidate;
    const attempt = this.#attempt;

    if (candidate === undefined || attempt === undefined) return;
    this.#resumeAcceptance(candidate, attempt);
  }

  applyOutcome(candidate: HandshakeCandidate, attempt: AttemptScope, outcome: HandshakeOutcome): void {
    if (!this.isCurrent(candidate)) return;
    this.#outcome = outcome;
    this.#resumeAcceptance(candidate, attempt);
  }

  #resumeAcceptance(candidate: HandshakeCandidate, attempt: AttemptScope): void {
    // The driver can end the attempt while it reports its capacity.
    if (attempt.hasCapacity && this.isCurrent(candidate)) {
      const outcome = this.#outcome;

      this.#outcome = undefined;

      if (outcome !== undefined) this.#prepareOutcome(candidate, attempt, outcome);
      else this.#commitAck(attempt);
    }

    if (!this.isCurrent(candidate) || !this.isBlocked) return;
    attempt.requestCapacity();
  }

  #prepareOutcome(candidate: HandshakeCandidate, attempt: AttemptScope, outcome: HandshakeOutcome): void {
    let result = outcome;
    let random: Uint8Array = NO_BYTES;

    if (outcome.kind === HandshakeOutcomeKind.Acceptance) {
      try {
        random = attempt.createRandomBytes();
      } catch {
        // A connection ID needs entropy. The refusal ends the attempt, so the peer's next Open starts another one.
        result = HandshakeDecision.HANDLER_FAILURE;
      }

      if (!this.isCurrent(candidate)) return;
    }

    let refusalReason: ErrorCode | undefined;
    let payload: Uint8Array = NO_BYTES;

    try {
      const targetPayload =
        candidate.catalog === undefined
          ? this.#payload
          : new HandshakePayload(candidate.catalog.oldestProtocol.handshake, this.#codec);

      switch (result.kind) {
        case HandshakeOutcomeKind.Failure:
          refusalReason = result.reason;
          break;
        case HandshakeOutcomeKind.Denial:
          refusalReason = ErrorCode.Denial;
          payload = targetPayload.encode(
            HandshakeValue.Refusal,
            candidate.catalog === undefined ? result.refusal : candidate.catalog.migrateRefusal(result.refusal)
          );
          break;
        case HandshakeOutcomeKind.Acceptance:
          payload = targetPayload.encode(
            HandshakeValue.Ack,
            candidate.catalog === undefined ? result.ack : candidate.catalog.migrateAck(result.ack)
          );
      }
    } catch {
      refusalReason = ErrorCode.MalformedMessage;
    }

    if (!this.isCurrent(candidate)) return;
    if (refusalReason !== undefined) {
      this.clear();
      attempt.finish(this.#refusals.createRefuse(candidate.id, refusalReason, payload));

      return;
    }

    const { id, core, protocol, fingerprint, deprecation, catalog } = candidate;

    this.#preparedAck = {
      control: {
        kind: FrameKind.Ack,
        id,
        connection: ConnectionIdentity.generateConnectionId(random),
        core,
        protocol,
        fingerprint,
        deprecation: deprecation?.note ?? null,
        payload
      },
      session: Object.freeze({ openId: id, core, protocol, ack: undefined, deprecation, catalog })
    };
    this.#commitAck(attempt);
  }

  #commitAck(attempt: AttemptScope): void {
    const preparedAck = this.#preparedAck;

    if (preparedAck === undefined) return;
    attempt.tryInstall(preparedAck.control, preparedAck.session);
  }

  clear(): void {
    this.#candidate = undefined;
    this.#attempt = undefined;
    this.#outcome = undefined;
    this.#preparedAck = undefined;
  }
}
