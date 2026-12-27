import { describe, expect, it } from 'vitest';

import { Requirement } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Quotient } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { NO_CHECKS, settle } from '@typeport/duplex-test-support/harness/channel';
import {
  createConnectedChannels,
  exchangeMessages,
  createValidationError,
  createProgress,
  SKIP_VALIDATION
} from '../support/validation.js';

describe('validation', () => {
  it('should reject invalid fields before sending', async () => {
    const { link, user, handledMessages } = createConnectedChannels();
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 13 }));

    link.deliver();
    await expect(quotient).rejects.toEqual(createValidationError([2], Requirement.Maximum));
    expect(handledMessages).toEqual([]);
  });

  it('should reject invalid fields when the client skips validation', async () => {
    const { link, user, handledMessages } = createConnectedChannels(SKIP_VALIDATION);
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 13 }));

    link.deliver();
    await expect(quotient).rejects.toEqual(createValidationError([2], Requirement.Maximum));
    expect(handledMessages).toEqual([]);
  });

  it('should accept fields at the declared maximum', async () => {
    const { link, user } = createConnectedChannels();
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 12 }));

    link.deliver();
    await expect(quotient).resolves.toEqual(new client.Quotient.Exact({ value: 2n }));
  });

  it('should report nested validation error paths', () => {
    const { calculator } = createConnectedChannels();
    const errors = [createProgress('divide', 'Add'), createProgress(''), createProgress('a'.repeat(33))].map(
      (message) => {
        try {
          calculator.send(message);

          return undefined;
        } catch (error) {
          return error;
        }
      }
    );

    expect(errors).toEqual([
      createValidationError([2, 1, 0], Requirement.Pattern),
      createValidationError([2, 0, 0], Requirement.MinLength),
      createValidationError([2, 0, 0], Requirement.MaxLength)
    ]);
  });

  it('should deliver unvalidated provider notifications when checks are disabled', async () => {
    const { link, user, calculator } = createConnectedChannels(NO_CHECKS, SKIP_VALIDATION);
    const names: string[] = [];

    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          names.push(message.steps[0]!.name);
        }
      })()
    );
    calculator.send(createProgress('Not Validated'));
    link.deliver();
    await settle();
    expect(names).toEqual(['Not Validated']);
  });

  it('should reject messages above the schema limit before sending', () => {
    const { user } = createConnectedChannels();
    const sendLog = () => user.send(new client.Log({ text: 'x'.repeat(4 * 1024 * 1024) }));

    expect(sendLog).toThrow(createValidationError([], Requirement.Limit));
  });

  it('should reject out of range request numbers', async () => {
    const { link, user } = createConnectedChannels(SKIP_VALIDATION);
    const stream = user.send(new client.Count({ to: 10_001 }));

    link.deliver();
    await Promise.resolve();
    link.deliver();
    await expect(stream.start()).rejects.toEqual(createValidationError([0], Requirement.Maximum));
  });

  it('should reject out of range stream items', async () => {
    const { link, user, retainedStreams } = createConnectedChannels(SKIP_VALIDATION);
    const { stream, response } = user.send(new client.Sum());

    link.deliver();
    void stream.send(1_000_001n);
    link.deliver();
    await expect(response).rejects.toEqual(createValidationError([], Requirement.Maximum));
    expect(retainedStreams).toHaveLength(1);
  });

  it('should reject incoming streams above the item limit', async () => {
    const window = { ...SKIP_VALIDATION, streamWindow: 2000 };
    const { link, user } = createConnectedChannels(window, window);
    const { stream, response } = user.send(new client.Sum());

    link.deliver();
    for (let index = 0; index <= 1000; index++) void stream.send(1n);
    await exchangeMessages(link);
    await expect(response).rejects.toEqual(createValidationError([], Requirement.MaxLength));
  });

  it('should reject excess stream items before sending', async () => {
    const window = { ...NO_CHECKS, streamWindow: 2000 };
    const { link, user } = createConnectedChannels(window, window);
    const { stream } = user.send(new client.Sum());

    link.deliver();
    for (let index = 0; index < 1000; index++) await stream.send(1n);

    const past = stream.send(1n);

    await expect(past).rejects.toEqual(createValidationError([], Requirement.MaxLength));
  });
});
