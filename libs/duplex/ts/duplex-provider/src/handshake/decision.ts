import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import type { AttemptCompletion } from '@typeport/duplex-channel/endpoint';

/** Thrown by an opening handler to refuse the client with the refusal its protocol declares. */
export class OpenDenial<Refusal = unknown> extends Error {
  override readonly name = 'OpenDenial';

  private constructor(readonly refusal: Refusal) {
    super('the provider denied the client');
  }

  static create<Refusal>(refusal: Refusal): OpenDenial<Refusal> {
    return new OpenDenial(refusal);
  }
}

export enum OpenOutcomeKind {
  Acceptance,
  Denial,
  Failure
}

export type OpenOutcome =
  | { readonly kind: OpenOutcomeKind.Acceptance; readonly ack: unknown }
  | { readonly kind: OpenOutcomeKind.Denial; readonly refusal: unknown }
  | { readonly kind: OpenOutcomeKind.Failure; readonly reason: ErrorCode };

export class OpenDecision {
  static readonly ACCEPTANCE: OpenOutcome = { kind: OpenOutcomeKind.Acceptance, ack: undefined };
  static readonly HANDLER_FAILURE: OpenOutcome = { kind: OpenOutcomeKind.Failure, reason: ErrorCode.HandlerFailure };

  static complete(decision: Promise<unknown>, completion: AttemptCompletion<OpenOutcome>): void {
    decision.then(
      (ack) => completion.complete({ kind: OpenOutcomeKind.Acceptance, ack }),
      (error: unknown) => completion.complete(OpenDecision.#createRefusal(error))
    );
  }

  static #createRefusal(error: unknown): OpenOutcome {
    if (error instanceof OpenDenial) return { kind: OpenOutcomeKind.Denial, refusal: error.refusal };
    if (!(error instanceof ChannelError)) return OpenDecision.HANDLER_FAILURE;

    return { kind: OpenOutcomeKind.Failure, reason: error.code ?? ErrorCode.HandlerFailure };
  }
}
