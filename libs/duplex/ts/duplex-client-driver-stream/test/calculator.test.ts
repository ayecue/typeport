import { execFileSync } from 'node:child_process';

import { afterEach, beforeAll, describe, expect, inject, it } from 'vitest';
import { ChannelError } from '@typeport/duplex-transport';

import { Add, Divide, DivisionFailure, Log, Quotient } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { BUILD_TIMEOUT, calculate, EXAMPLE, resolveExamplePath, calculators } from './support/calculator.js';

beforeAll(() => {
  execFileSync(
    'cargo',
    ['build', '--quiet', '--package', 'duplex-provider-driver-stream', '--features', 'stdio', '--example', EXAMPLE],
    {
      cwd: inject('rust'),
      stdio: 'inherit'
    }
  );
  execFileSync(resolveExamplePath(), { input: '', stdio: ['pipe', 'ignore', 'inherit'] });
}, BUILD_TIMEOUT);

afterEach(() => {
  for (const calculator of calculators.splice(0)) calculator.kill();
});

describe('the Rust calculator over standard input and output', () => {
  it('should reply to a request', async () => {
    const { user } = calculate();
    const sum = await user.send(new Add({ a: 20n, b: 22n }));

    expect(sum).toBe(42n);
  });

  it('should request confirmation before replying', async () => {
    const { user } = calculate();
    const quotient = await user.send(new Divide({ dividend: 7n, divisor: 2n }));

    expect(quotient).toEqual(new Quotient.WithRemainder({ value: 3n, remainder: 1n }));
  });

  it('should fail a declined request', async () => {
    const { user } = calculate(false);
    const quotient = user.send(new Divide({ dividend: 7n, divisor: 2n }));

    await expect(quotient).rejects.toEqual(ChannelError.fail(DivisionFailure.Refusal));
  });

  it('should report the declared failure for division by zero', async () => {
    const { user } = calculate();
    const quotient = user.send(new Divide({ dividend: 7n, divisor: 0n }));

    await expect(quotient).rejects.toEqual(ChannelError.fail(DivisionFailure.ByZero));
  });

  it('should notify the user', async () => {
    const { user, confirmer } = calculate();
    const waitForNote = confirmer.waitForNote();

    user.send(new Log({ text: 'halfway' }));
    await waitForNote;
    expect(confirmer.notes).toEqual(['halfway']);
  });

  it('should exit on input EOF', async () => {
    const { user, calculator } = calculate();

    await user.send(new Add({ a: 1n, b: 1n }));

    const exitEvent = new Promise<number | null>((resolve) => calculator.once('exit', resolve));

    calculator.stdin.end();
    expect(await exitEvent).toBe(0);
  });
});
