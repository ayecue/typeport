import { afterEach, describe, expect, it, vi } from 'vitest';

import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import { Add, Count, Sum } from '../../calculator.client.generated.js';
import { Adder } from '../../support/channel.js';
import { connect } from '../../support/channel/batching.js';
import { BatchCounter, Counter, WINDOW } from '../../support/streams.js';

afterEach(() => vi.restoreAllMocks());

describe('stream batches on Node', () => {
  it('should_batch_independent_requests_without_waiting_for_stream_callbacks', async () => {
    const { user, calculator, client, provider, scheduler } = connect(new Counter());

    // Keep handler budget yields independent of machine load in this batching test.
    vi.spyOn(scheduler, 'getTime').mockReturnValue(0);
    calculator.use(new Adder());
    await user.send(new Add({ a: 1n, b: 2n }));

    const requests = vi.spyOn(client, 'submit');
    const replies = vi.spyOn(provider, 'submit');
    const deferred = vi.spyOn(provider, 'deferStreamFlush');
    const inputs = [1n, 2n, 3n, 4n, 5n];
    const results = await Promise.all(inputs.map((a) => user.send(new Add({ a, b: 1n }))));

    expect(results).toEqual([2n, 3n, 4n, 5n, 6n]);
    expect(requests).toHaveBeenCalledTimes(1);
    expect(replies).toHaveBeenCalledTimes(1);
    expect(deferred).not.toHaveBeenCalled();
    user.close();
  });

  it('should_deliver_message_items_and_end_across_single_item_grants', async () => {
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
  ])('should_send_one_batch_per_full_window_with_$mode', async ({ Router }) => {
    const { user, provider, client } = connect(new Router());

    // Finish the handshake before counting stream batches.
    await user.send(new Count({ to: 1 })).end();

    const requests = vi.spyOn(client, 'submit');
    const replies = vi.spyOn(provider, 'submit');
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

  it('should_flush_awaited_writes_before_the_next_tick', async () => {
    const to = 2048;
    const { user, provider } = connect(new Counter(), to);

    await user.send(new Count({ to: 1 })).end();

    const replies = vi.spyOn(provider, 'submit');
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

  it('should_flush_on_close_and_ignore_the_deferred_callback', async () => {
    const { user, calculator, provider } = connect(new BatchCounter());

    await user.send(new Count({ to: 1 })).end();

    const replies = vi.spyOn(provider, 'submit');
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

  it('should_refill_at_half_window_even_when_reading_stops', async () => {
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
