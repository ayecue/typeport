import { Downstream } from '@typeport/duplex-transport-http';
import { describe, expect, it, vi } from 'vitest';
import { ChannelError, type Transport } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import { Security, SecurityRole } from '@typeport/duplex-security';

import {
  Add,
  Count,
  Divide,
  DivisionFailure,
  Log,
  Sum,
  UserChannel
} from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CalculatorChannel,
  Phase,
  Progress as ProviderProgress
} from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { serveCalculator } from './support/calculator.js';
import { calculate } from './support/client.js';
import { DOWNSTREAMS } from './support/server.js';

describe.each(DOWNSTREAMS)('the calculator over HTTP, downstream by %s', (downstream) => {
  it('should support replies failures bidirectional streams and notifications', async () => {
    const { user, notes } = await calculate(downstream);

    expect(await Promise.all([1n, 2n, 3n].map((a) => user.send(new Add({ a, b: 1n }))))).toEqual([2n, 3n, 4n]);
    await expect(user.send(new Divide({ dividend: 1n, divisor: 0n }))).rejects.toEqual(
      ChannelError.fail(DivisionFailure.ByZero)
    );

    const count = user.send(new Count({ to: 100 }));
    const items: number[] = [];

    for await (const item of count) items.push(item);
    expect(items).toHaveLength(100);
    expect(await count.end()).toBe(5050n);

    const { stream, response } = user.send(new Sum());

    for (let term = 1n; term <= 100n; term++) await stream.send(term);
    await stream.end(undefined);
    expect(await response).toBe(5050n);
    user.send(new Log({ text: 'halfway' }));
    await vi.waitFor(() => expect(notes).toEqual(['halfway']));
  });

  it('should deliver beyond backlog capacity without overload', async () => {
    const { user, transport, notes } = await calculate(downstream, { maxBacklog: 64 * 1024 });
    const text = 'x'.repeat(20_000);

    for (let index = 0; index < 40; index++) user.send(new Log({ text: `${index} ${text}` }));
    await vi.waitFor(() => expect(notes).toHaveLength(40), 10_000);
    expect(notes.map((note) => Number.parseInt(note, 10))).toEqual(Array.from({ length: 40 }, (_, index) => index));
    expect(transport.endReason).toBeUndefined();
  });

  it('should defer a record until the previous record is acknowledged', async () => {
    let channel!: CalculatorChannel;
    const { user, transport, notes } = await calculate(downstream, {
      maxBacklog: 1024,
      configure: (created) => serveCalculator(created, (served) => (channel = served))
    });
    const note = 'x'.repeat(700);

    // A POST delivers the first note, so the poll that is already open can't acknowledge it.
    for (let count = 2; count <= 6; count += 2) {
      user.send(new Log({ text: note }));
      await vi.waitFor(() => expect(notes).toHaveLength(count - 1));
      channel.send(new ProviderProgress({ phase: Phase.Active, doneShare: null, steps: [], note, counts: {} }));
      await vi.waitFor(() => expect(notes).toHaveLength(count), 5_000);
    }

    expect(transport.endReason).toBeUndefined();
  });

  it('should acknowledge downstream records while a data post waits for reads', async () => {
    let provider!: Transport;
    let channel!: CalculatorChannel;
    let pending = false;
    let overlappingPosts = false;
    const { user, transport, notes } = await calculate(
      downstream,
      {
        maxBacklog: 1024,
        configure: (created) => {
          provider = created;

          return serveCalculator(created, (served) => (channel = served));
        }
      },
      {},
      async (input, init) => {
        if (pending && init?.method === 'POST') overlappingPosts = true;
        if (!(init?.body instanceof Uint8Array) || init.body.byteLength === 0) return fetch(input, init);
        pending = true;
        try {
          return await fetch(input, init);
        } finally {
          pending = false;
        }
      }
    );

    expect(await user.send(new Add({ a: 1n, b: 2n }))).toBe(3n);
    await vi.waitFor(() => expect(pending).toBe(false));
    provider.pause();
    user.send(new Log({ text: 'client message' }));
    await vi.waitFor(() => expect(pending).toBe(true));

    // Either note fits alone. Only an advancing peer cursor can make room for the second.
    const expected = ['a'.repeat(700), 'b'.repeat(700)];

    for (const [index, note] of expected.entries()) {
      channel.send(new ProviderProgress({ phase: Phase.Active, doneShare: null, steps: [], note, counts: {} }));
      await vi.waitFor(() => expect(notes).toHaveLength(index + 1));
    }

    expect(pending).toBe(true);
    expect(overlappingPosts).toBe(false);
    provider.resume();
    await vi.waitFor(() => expect(notes).toEqual([...expected, 'client message']));
    expect(transport.endReason).toBeUndefined();
    expect(provider.endReason).toBeUndefined();
  });

  it('should serve a noise encrypted transport', async () => {
    const identity = new Uint8Array(32).fill(7);
    const { user } = await calculate(
      downstream,
      { transport: { security: new Security({ role: SecurityRole.Responder, identity }) } },
      {
        security: new Security({
          role: SecurityRole.Initiator,
          verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(identity)])
        })
      }
    );

    expect(await user.send(new Add({ a: 20n, b: 22n }))).toBe(42n);
  });

  it('should notify the client of provider close', async () => {
    let channel!: CalculatorChannel;
    const { user } = await calculate(downstream, {
      configure: (transport) => {
        channel = new CalculatorChannel(transport, { healthCheck: false });
      }
    });

    await vi.waitFor(() => expect(channel.connection).toBeDefined());
    channel.close(ErrorCode.Cancellation);
    await vi.waitFor(() => expect(user.closeReason).toBe(ErrorCode.Cancellation));
  });

  it('should notify the provider on last channel close and reuse the transport', async () => {
    let channel!: CalculatorChannel;
    const { server, user, transport } = await calculate(downstream, {
      configure: (created) => serveCalculator(created, (served) => (channel = served))
    });

    await user.send(new Add({ a: 1n, b: 1n }));
    expect(channel.connection).toBeDefined();
    user.close();
    await vi.waitFor(() => expect(channel.connection).toBeUndefined());

    const next = new UserChannel(transport, { healthCheck: false });

    expect(await next.send(new Add({ a: 20n, b: 22n }))).toBe(42n);
    expect(server.size).toBe(1);
  });

  it('should end both transports on server close', async () => {
    const transports: Transport[] = [];
    const { server, user, transport } = await calculate(downstream, {
      configure: (created) => {
        transports.push(created);

        return serveCalculator(created);
      }
    });

    await user.send(new Add({ a: 1n, b: 1n }));
    await server.close();
    await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.ConnectionLoss));
    expect(transports.map(({ endReason }) => endReason)).toEqual([ErrorCode.ConnectionLoss]);
  });
});

describe('the calculator over HTTP, downstream by long polls', () => {
  it('should return each response in its request post', async () => {
    const methods: string[] = [];
    const { user } = await calculate(Downstream.LongPoll, {}, {}, (input, init) => {
      methods.push(init?.method ?? 'GET');

      return fetch(input, init);
    });

    await user.send(new Add({ a: 0n, b: 0n }));
    methods.length = 0;
    for (let index = 0n; index < 20n; index++) expect(await user.send(new Add({ a: index, b: 1n }))).toBe(index + 1n);
    expect(methods.filter((method) => method === 'POST')).toHaveLength(20);
    expect(methods.length).toBeLessThanOrEqual(22);
  });
});
