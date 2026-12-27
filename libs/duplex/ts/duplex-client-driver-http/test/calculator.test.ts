import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { Bundle, ChannelError } from '@typeport/duplex-transport';
import { LengthEnvelope } from '@typeport/typecast-binary';
import { RecordStream } from '@typeport/typecast-stream';

import { Downstream } from '../src/index.js';
import {
  Add,
  Count,
  Divide,
  DivisionFailure,
  Log,
  Phase,
  Quotient,
  Sum
} from '@typeport/duplex-test-support/fixtures/calculator.client';
import { BUILD_TIMEOUT, CalculatorExample } from './support/example.js';
import { calculate, calculators } from './support/calculator.js';

beforeAll(() => CalculatorExample.build(), BUILD_TIMEOUT);

afterEach(() => {
  for (const { calculator, owner } of calculators.splice(0)) {
    owner?.dispose();
    calculator.stop();
  }
});

describe.each<Downstream>([Downstream.LongPoll, Downstream.Events, Downstream.Stream])(
  'the Rust calculator over HTTP, downstream by %s',
  (downstream) => {
    it('should respond to a calculator request', async () => {
      const { user } = await calculate(downstream);
      const sum = await user.send(new Add({ a: 20n, b: 22n }));

      expect(sum).toBe(42n);
    });

    it('should match concurrent requests to their responses', async () => {
      const { user } = await calculate(downstream);
      const sums = await Promise.all(
        Array.from({ length: 50 }, (_, index) => user.send(new Add({ a: BigInt(index), b: 1n })))
      );

      expect(sums).toEqual(Array.from({ length: 50 }, (_, index) => BigInt(index + 1)));
    });

    it('should return the declared division by zero failure', async () => {
      const { user } = await calculate(downstream);
      const quotient = user.send(new Divide({ dividend: 7n, divisor: 0n }));

      await expect(quotient).rejects.toEqual(ChannelError.fail(DivisionFailure.ByZero));
      await expect(user.send(new Divide({ dividend: 7n, divisor: 2n }))).resolves.toEqual(
        new Quotient.WithRemainder({ value: 3n, remainder: 1n })
      );
    });

    it('should stream responses beyond the receive window', async () => {
      const { user } = await calculate(downstream);
      const stream = user.send(new Count({ to: 100 }));
      const start = await stream.start();
      const items: number[] = [];

      for await (const item of stream) items.push(item);
      expect(start).toBe(Phase.Active);
      expect(items).toEqual(Array.from({ length: 100 }, (_, index) => index + 1));
      expect(await stream.end()).toBe(5050n);
    });

    it('should respond to streamed calculator inputs', async () => {
      const { user } = await calculate(downstream);
      const { stream, response } = user.send(new Sum());

      for (let term = 1n; term <= 100n; term++) await stream.send(term);
      await stream.end(undefined);
      expect(await response).toBe(5050n);
    });

    it('should deliver notifications without a request', async () => {
      const { user, notes } = await calculate(downstream);
      const waitForNote = notes.waitForNote();

      user.send(new Log({ text: 'halfway' }));
      await waitForNote;
      expect(notes.notes).toEqual(['halfway']);
    });
  }
);

describe('the Rust calculator over HTTP, downstream by long polls', () => {
  it('should respond within each post while the poll waits', async () => {
    const requests: string[] = [];
    const countRequests = ((input: string, init?: RequestInit) => {
      requests.push(init?.method ?? 'GET');

      return fetch(input, init);
    }) as typeof fetch;
    const { user } = await calculate(Downstream.LongPoll, countRequests);

    await user.send(new Add({ a: 0n, b: 0n }));
    requests.length = 0;

    const sums = [];

    for (let index = 0; index < 20; index++) sums.push(await user.send(new Add({ a: BigInt(index), b: 1n })));
    expect(sums).toEqual(Array.from({ length: 20 }, (_, index) => BigInt(index + 1)));
    expect(requests.filter((method) => method === 'POST')).toHaveLength(20);
    expect(requests.filter((method) => method === 'GET').length).toBeLessThanOrEqual(2);
  });
});

describe('the batches of the Rust calculator over HTTP', () => {
  it('should send concurrent bundles in one post', async () => {
    const requests: string[] = [];
    const countRequests = ((input: string, init?: RequestInit) => {
      requests.push(init?.method ?? 'GET');

      return fetch(input, init);
    }) as typeof fetch;
    const { user } = await calculate(Downstream.LongPoll, countRequests);

    await user.send(new Add({ a: 0n, b: 0n }));
    requests.length = 0;

    const sums = await Promise.all(
      Array.from({ length: 10 }, (_, index) =>
        user.send(new Add({ a: BigInt(index), b: 1n }), { bundle: Bundle.createWithKey(index + 1) })
      )
    );

    expect(sums).toEqual(Array.from({ length: 10 }, (_, index) => BigInt(index + 1)));
    expect(requests.filter((method) => method === 'POST')).toHaveLength(1);
  });
});

describe('the transports of the Rust calculator over HTTP', () => {
  it('should assign a unique transport ID on the first POST', async () => {
    const calculator = await CalculatorExample.start(Downstream.LongPoll);

    calculators.push({ calculator });

    const handshakeBatch = RecordStream.enclose(LengthEnvelope.instance, Uint8Array.of(1, 0));
    const openResponse = await fetch(calculator.url, {
      method: 'POST',
      headers: { 'content-type': 'application/octet-stream' },
      body: handshakeBatch
    });

    expect(openResponse.headers.get('duplex-transport')).toMatch(/^[0-9a-f]{32}$/);
  });

  it('should refuse requests for unknown transport ids', async () => {
    const calculator = await CalculatorExample.start(Downstream.LongPoll);

    calculators.push({ calculator });

    const guessedHeaders = { 'duplex-transport': '0123456789abcdef0123456789abcdef' };
    const pollResponse = await fetch(calculator.url, { headers: guessedHeaders });
    const postResponse = await fetch(calculator.url, {
      method: 'POST',
      headers: guessedHeaders,
      body: new Uint8Array(1)
    });
    const unnamedResponse = await fetch(calculator.url);

    expect(pollResponse.status).toBe(404);
    expect(postResponse.status).toBe(404);
    expect(unnamedResponse.status).toBe(400);
  });

  it.each<Downstream>([Downstream.LongPoll, Downstream.Events, Downstream.Stream])(
    'should send transport ids only in headers with %s downstream',
    async (downstream) => {
      const urls: string[] = [];
      const recordUrls = ((input: string, init?: RequestInit) => {
        urls.push(input);

        return fetch(input, init);
      }) as typeof fetch;
      const { user } = await calculate(downstream, recordUrls);

      await user.send(new Add({ a: 1n, b: 2n }));
      expect(urls.length).toBeGreaterThan(1);
      expect(urls.filter((url) => url.includes('?'))).toEqual([]);
    }
  );
});
