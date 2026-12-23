import { PassThrough } from 'node:stream';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { StreamDriver } from '../../../../duplex-driver-stream/src/index.js';
import { SETTLE_ROUNDS } from '../../../src/const.js';
import { ChannelError, ErrorCode } from '../../../src/index.js';
import { Add, Count, Sum, UserChannel } from '../../calculator.client.generated.js';
import { CalculatorChannel } from '../../calculator.provider.generated.js';
import { Adder } from '../../support/channel.js';
import { BatchCounter, Counter, STREAM_OPTIONS, WINDOW } from '../../support/streams.js';

function connect(counter: Counter | BatchCounter, streamWindow = WINDOW) {
  const requests = new PassThrough();
  const replies = new PassThrough();
  const client = new StreamDriver(replies, requests);
  const provider = new StreamDriver(requests, replies);
  const calculator = new CalculatorChannel(provider, { ...STREAM_OPTIONS, streamWindow }).use(counter);
  const user = new UserChannel(client, { ...STREAM_OPTIONS, streamWindow });

  return { user, calculator, client, provider };
}

afterEach(() => vi.restoreAllMocks());

describe('stream batches on Node', () => {
  it('batches independent requests without waiting for a stream callback', async () => {
    const { user, calculator, client, provider } = connect(new Counter());

    // Keep handler budget yields independent of machine load in this batching test.
    vi.spyOn(provider, 'getTime').mockReturnValue(0);
    calculator.use(new Adder());
    await user.send(new Add({ a: 1n, b: 2n }));

    const requests = vi.spyOn(client, 'send');
    const replies = vi.spyOn(provider, 'send');
    const deferred = vi.spyOn(provider, 'deferStreamFlush');
    const inputs = [1n, 2n, 3n, 4n, 5n];
    const results = await Promise.all(inputs.map((a) => user.send(new Add({ a, b: 1n }))));

    expect(results).toEqual([2n, 3n, 4n, 5n, 6n]);
    expect(requests).toHaveBeenCalledTimes(1);
    expect(replies).toHaveBeenCalledTimes(1);
    expect(deferred).not.toHaveBeenCalled();
    user.close();
  });

  it('delivers message items and their end across single-item grants', async () => {
    const { user } = connect(new Counter(), 1);
    const { stream, response } = user.send(new Sum());

    await stream.sendAll([1n, 2n, 3n]);
    await stream.end(undefined);
    await expect(response).resolves.toBe(6n);
    user.close();
  });

  it.each([
    { mode: 'send', Router: Counter },
    { mode: 'sendAll', Router: BatchCounter }
  ])('sends one batch per full window with $mode', async ({ Router }) => {
    const { user, provider, client } = connect(new Router());

    // Finish the handshake before counting stream batches.
    await user.send(new Count({ to: 1 })).end();

    const requests = vi.spyOn(client, 'send');
    const replies = vi.spyOn(provider, 'send');
    const to = WINDOW * 3;
    const stream = user.send(new Count({ to }));
    let received = 0;

    for await (const item of stream) expect(item).toBe(++received);
    expect(received).toBe(to);
    expect(await stream.end()).toBe(BigInt((to * (to + 1)) / 2));
    // The request and initial grant share a batch, as do the last items and end.
    expect(requests).toHaveBeenCalledTimes(3);
    expect(replies).toHaveBeenCalledTimes(3);
    user.close();
  });

  it('flushes a long run of awaited writes even while the next tick is pending', async () => {
    const to = SETTLE_ROUNDS * 2;
    const { user, provider } = connect(new Counter(), to);

    await user.send(new Count({ to: 1 })).end();

    const replies = vi.spyOn(provider, 'send');
    let firstTick = -1;
    const defer = provider.deferStreamFlush.bind(provider);

    vi.spyOn(provider, 'deferStreamFlush').mockImplementation((flush) => {
      defer(() => {
        if (firstTick === -1) firstTick = replies.mock.calls.length;
        flush();
      });
    });
    expect(await user.send(new Count({ to })).end()).toBe(BigInt((to * (to + 1)) / 2));
    expect(firstTick).toBeGreaterThan(0);
    user.close();
  });

  it('flushes on close and ignores the deferred callback afterwards', async () => {
    const { user, calculator, provider } = connect(new BatchCounter());

    await user.send(new Count({ to: 1 })).end();

    const replies = vi.spyOn(provider, 'send');
    const pending = new Promise<() => void>((resolve) => {
      vi.spyOn(provider, 'deferStreamFlush').mockImplementationOnce(resolve);
    });
    const response = user.send(new Count({ to: 3 }));
    const flush = await pending;

    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(replies).not.toHaveBeenCalled();
    calculator.close();
    expect(replies).toHaveBeenCalledTimes(1);
    flush();
    expect(replies).toHaveBeenCalledTimes(1);
    await expect(response.end()).resolves.toBe(6n);
  });

  it('refills at half the window even when the reader stops there', async () => {
    const counter = new Counter();
    const { user } = connect(counter);
    const stream = user.send(new Count({ to: 2 * WINDOW }));

    for (let index = 1; index <= WINDOW / 2; index++) expect((await stream.next()).value).toBe(index);
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(counter.sentItems).toHaveLength(WINDOW + WINDOW / 2);
    stream.cancel();
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await new Promise<void>((resolve) => setImmediate(resolve));
    expect(counter.sentItems.at(-1)).toEqual(ChannelError.reject(ErrorCode.Cancellation));
    user.close();
  });
});
