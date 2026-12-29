import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { describe, expect, it, vi } from 'vitest';

import { HandshakeDecision, HandshakeDenial, HandshakeOutcomeKind } from '../src/handshake/decision.js';
import { createCompletion } from './support/completion.js';

describe('HandshakeDenial and HandshakeDecision', () => {
  it('should expose open denial name message and refusal payload', () => {
    const refusal = { code: 'denied', detail: 7 };
    const denial = HandshakeDenial.create(refusal);

    expect(denial).toBeInstanceOf(Error);
    expect(denial).toBeInstanceOf(HandshakeDenial);
    expect(denial.name).toBe('HandshakeDenial');
    expect(denial.message).toBe('the provider denied the client');
    expect(denial.refusal).toBe(refusal);
    expect(HandshakeDenial.create(undefined).refusal).toBeUndefined();
    expect(HandshakeDecision.ACCEPTANCE).toEqual({ kind: HandshakeOutcomeKind.Acceptance, ack: undefined });
    expect(HandshakeDecision.HANDLER_FAILURE).toEqual({
      kind: HandshakeOutcomeKind.Failure,
      reason: ErrorCode.HandlerFailure
    });
  });

  it('should complete acceptance asynchronously with resolved ack including undefined', async () => {
    const { completion, complete } = createCompletion();
    const ack = { accepted: true };
    const decision = Promise.resolve(ack);

    HandshakeDecision.complete(decision, completion);

    expect(complete).not.toHaveBeenCalled();
    await decision;
    await Promise.resolve();

    expect(complete).toHaveBeenCalledExactlyOnceWith({ kind: HandshakeOutcomeKind.Acceptance, ack });
    expect(complete.mock.calls[0]![0]).toMatchObject({ ack });

    const undef = createCompletion();

    HandshakeDecision.complete(Promise.resolve(undefined), undef.completion);
    await vi.waitFor(() =>
      expect(undef.complete).toHaveBeenCalledWith({ kind: HandshakeOutcomeKind.Acceptance, ack: undefined })
    );
  });

  it('should complete open denials with their declared refusal payload', async () => {
    const { completion, complete } = createCompletion();
    const refusalPayload = { reason: 'credentials' };
    const decision = Promise.reject(HandshakeDenial.create(refusalPayload));

    HandshakeDecision.complete(decision, completion);
    await vi.waitFor(() => expect(complete).toHaveBeenCalledTimes(1));

    expect(complete).toHaveBeenCalledWith({ kind: HandshakeOutcomeKind.Denial, refusal: refusalPayload });
    expect(complete.mock.calls[0]![0]).toEqual({ kind: HandshakeOutcomeKind.Denial, refusal: refusalPayload });
  });

  it('should map channel errors to failure outcomes using their code or handler failure fallback', async () => {
    const coded = createCompletion();
    const codedDecision = Promise.reject(ChannelError.reject(ErrorCode.Overload));

    HandshakeDecision.complete(codedDecision, coded.completion);
    await vi.waitFor(() => expect(coded.complete).toHaveBeenCalledTimes(1));
    expect(coded.complete).toHaveBeenCalledWith({ kind: HandshakeOutcomeKind.Failure, reason: ErrorCode.Overload });

    const codedEnd = createCompletion();
    const codedEndDecision = Promise.reject(ChannelError.createChannelEnd(ErrorCode.ConnectionLoss));

    HandshakeDecision.complete(codedEndDecision, codedEnd.completion);
    await vi.waitFor(() =>
      expect(codedEnd.complete).toHaveBeenCalledWith({
        kind: HandshakeOutcomeKind.Failure,
        reason: ErrorCode.ConnectionLoss
      })
    );

    const codeless = createCompletion();
    const codelessDecision = Promise.reject(ChannelError.fail(new Error('domain failure')));

    HandshakeDecision.complete(codelessDecision, codeless.completion);
    await vi.waitFor(() => expect(codeless.complete).toHaveBeenCalledTimes(1));
    expect(codeless.complete.mock.calls[0]![0]).toEqual({
      kind: HandshakeOutcomeKind.Failure,
      reason: ErrorCode.HandlerFailure
    });
  });

  it.each([new Error('boom'), 'string failure', null, 42])(
    'should map non channel throwables to handler failure outcome',
    async (thrownValue) => {
      const { completion, complete } = createCompletion();

      HandshakeDecision.complete(Promise.reject(thrownValue), completion);
      await vi.waitFor(() => expect(complete).toHaveBeenCalledTimes(1));

      expect(complete.mock.calls[0]![0]).toBe(HandshakeDecision.HANDLER_FAILURE);
      expect(complete).toHaveBeenCalledWith({ kind: HandshakeOutcomeKind.Failure, reason: ErrorCode.HandlerFailure });
    }
  );
});
