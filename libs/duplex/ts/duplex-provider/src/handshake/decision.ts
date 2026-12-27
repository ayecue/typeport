import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import type { AttemptCompletion } from '@typeport/duplex-channel/endpoint';

/** Thrown by a handshake handler to refuse the client with the refusal its protocol declares. */
export class HandshakeDenial<Refusal = unknown> extends Error {
  override readonly name = 'HandshakeDenial';

  private constructor(readonly refusal: Refusal) {
    super('the provider denied the client');
  }

  static create<Refusal>(refusal: Refusal): HandshakeDenial<Refusal> {
    return new HandshakeDenial(refusal);
  }
}

export enum HandshakeOutcomeKind {
  Acceptance,
  Denial,
  Failure
}

export type HandshakeOutcome =
  | { readonly kind: HandshakeOutcomeKind.Acceptance; readonly ack: unknown }
  | { readonly kind: HandshakeOutcomeKind.Denial; readonly refusal: unknown }
  | { readonly kind: HandshakeOutcomeKind.Failure; readonly reason: ErrorCode };

export class HandshakeDecision {
  static readonly ACCEPTANCE: HandshakeOutcome = { kind: HandshakeOutcomeKind.Acceptance, ack: undefined };
  static readonly HANDLER_FAILURE: HandshakeOutcome = {
    kind: HandshakeOutcomeKind.Failure,
    reason: ErrorCode.HandlerFailure
  };

  static complete(decision: Promise<unknown>, completion: AttemptCompletion<HandshakeOutcome>): void {
    decision.then(
      (ack) => completion.complete({ kind: HandshakeOutcomeKind.Acceptance, ack }),
      (error: unknown) => completion.complete(HandshakeDecision.#createRefusal(error))
    );
  }

  static #createRefusal(error: unknown): HandshakeOutcome {
    if (error instanceof HandshakeDenial) return { kind: HandshakeOutcomeKind.Denial, refusal: error.refusal };
    if (!(error instanceof ChannelError)) return HandshakeDecision.HANDLER_FAILURE;

    return { kind: HandshakeOutcomeKind.Failure, reason: error.code ?? ErrorCode.HandlerFailure };
  }
}
