import { describe, expect, it } from 'vitest';

import { Requirement } from '../../src/definition.generated.js';
import * as client from '../calculator.client.generated.js';
import { Quotient } from '../calculator.provider.generated.js';
import * as provider from '../calculator.provider.generated.js';
import { NO_CHECKS, settle } from '../support/channel.js';
import {
  createConnectedChannels,
  exchangeMessages,
  createValidationError,
  createProgress,
  SKIP_VALIDATION
} from '../support/validation.js';

describe('validation', () => {
  it('should fail a message whose field breaks its requirement before sending it', async () => {
    const { link, user, handledMessages } = createConnectedChannels();
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 13 }));

    link.deliver();
    await expect(quotient).rejects.toEqual(createValidationError([2], Requirement.Maximum));
    expect(handledMessages).toEqual([]);
  });

  it("should reject a field breaking its requirement that the client didn't validate", async () => {
    const { link, user, handledMessages } = createConnectedChannels(SKIP_VALIDATION);
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 13 }));

    link.deliver();
    await expect(quotient).rejects.toEqual(createValidationError([2], Requirement.Maximum));
    expect(handledMessages).toEqual([]);
  });

  it('should accept what meets its requirements', async () => {
    const { link, user } = createConnectedChannels();
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n, precision: 12 }));

    link.deliver();
    await expect(quotient).resolves.toEqual(new client.Quotient.Exact({ value: 2n }));
  });

  it('should name where a nested value breaks its requirement', () => {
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

  it('should omit what the provider sends unvalidated by the client', async () => {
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

  it('should fail a message past its limit before sending it', () => {
    const { user } = createConnectedChannels();
    const sendLog = () => user.send(new client.Log({ text: 'x'.repeat(4 * 1024 * 1024) }));

    expect(sendLog).toThrow(createValidationError([], Requirement.Limit));
  });

  it('should reject a number past its bounds', async () => {
    const { link, user } = createConnectedChannels(SKIP_VALIDATION);
    const stream = user.send(new client.Count({ to: 10_001 }));

    link.deliver();
    await Promise.resolve();
    link.deliver();
    await expect(stream.start()).rejects.toEqual(createValidationError([0], Requirement.Maximum));
  });

  it('should reject a stream item past its bounds', async () => {
    const { link, user, retainedStreams } = createConnectedChannels(SKIP_VALIDATION);
    const { stream, response } = user.send(new client.Sum());

    link.deliver();
    void stream.send(1_000_001n);
    link.deliver();
    await expect(response).rejects.toEqual(createValidationError([], Requirement.Maximum));
    expect(retainedStreams).toHaveLength(1);
  });

  it('should reject a stream past the most items it has', async () => {
    const window = { ...SKIP_VALIDATION, streamWindow: 2000 };
    const { link, user } = createConnectedChannels(window, window);
    const { stream, response } = user.send(new client.Sum());

    link.deliver();
    for (let index = 0; index <= 1000; index++) void stream.send(1n);
    await exchangeMessages(link);
    await expect(response).rejects.toEqual(createValidationError([], Requirement.MaxLength));
  });

  it('should fail an item past the most a stream has before sending it', async () => {
    const window = { ...NO_CHECKS, streamWindow: 2000 };
    const { link, user } = createConnectedChannels(window, window);
    const { stream } = user.send(new client.Sum());

    link.deliver();
    for (let index = 0; index < 1000; index++) await stream.send(1n);

    const past = stream.send(1n);

    await expect(past).rejects.toEqual(createValidationError([], Requirement.MaxLength));
  });
});
