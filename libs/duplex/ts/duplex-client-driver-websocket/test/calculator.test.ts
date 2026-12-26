import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { ChannelError } from '@typeport/duplex-transport';

import { Add, Count, Divide, DivisionFailure, Log, Phase, Quotient, Sum } from './calculator.client.generated.js';
import { BUILD_TIMEOUT, CalculatorExample } from './support/example.js';
import { calculate, calculators } from './support/calculator.js';

beforeAll(() => CalculatorExample.build(), BUILD_TIMEOUT);

afterEach(() => {
  for (const { calculator, user, owner } of calculators.splice(0)) {
    user.close();
    owner.dispose();
    calculator.stop();
  }
});

describe('the Rust calculator over a WebSocket', () => {
  it('should_respond_to_a_message', async () => {
    const { user } = await calculate();
    const sum = await user.send(new Add({ a: 20n, b: 22n }));

    expect(sum).toBe(42n);
  });

  it('should_match_concurrent_responses_to_requests', async () => {
    const { user } = await calculate();
    const sums = await Promise.all(
      Array.from({ length: 50 }, (_, index) => user.send(new Add({ a: BigInt(index), b: 1n })))
    );

    expect(sums).toEqual(Array.from({ length: 50 }, (_, index) => BigInt(index + 1)));
  });

  it('should_fail_division_by_zero_with_its_declared_failure', async () => {
    const { user } = await calculate();
    const quotient = user.send(new Divide({ dividend: 7n, divisor: 0n }));

    await expect(quotient).rejects.toEqual(ChannelError.fail(DivisionFailure.ByZero));
    await expect(user.send(new Divide({ dividend: 7n, divisor: 2n }))).resolves.toEqual(
      new Quotient.WithRemainder({ value: 3n, remainder: 1n })
    );
  });

  it('should_stream_a_response_longer_than_its_window', async () => {
    const { user } = await calculate();
    const stream = user.send(new Count({ to: 100 }));
    const start = await stream.start();
    const items: number[] = [];

    for await (const item of stream) items.push(item);
    expect(start).toBe(Phase.Active);
    expect(items).toEqual(Array.from({ length: 100 }, (_, index) => index + 1));
    expect(await stream.end()).toBe(5050n);
  });

  it('should_respond_to_streamed_terms', async () => {
    const { user } = await calculate();
    const { stream, response } = user.send(new Sum());

    for (let term = 1n; term <= 100n; term++) await stream.send(term);
    await stream.end(undefined);
    expect(await response).toBe(5050n);
  });

  it('should_notify_the_user_without_a_request', async () => {
    const { user, notes } = await calculate();
    const waitForNote = notes.waitForNote();

    user.send(new Log({ text: 'halfway' }));
    await waitForNote;
    expect(notes.notes).toEqual(['halfway']);
  });
});
