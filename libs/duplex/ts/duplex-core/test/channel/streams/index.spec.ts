import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ChannelError, ErrorCode, type ResponseWriter } from '../../../src/index.js';
import * as client from '../../calculator.client.generated.js';
import { Phase } from '../../calculator.provider.generated.js';
import * as provider from '../../calculator.provider.generated.js';
import { MemoryLink, NO_CHECKS, restoreMocksAndTimers, zeroRandomValues } from '../../support/channel.js';
import {
  BatchCounter,
  createConnectedChannels,
  Counter,
  exchange,
  STREAM_OPTIONS,
  WINDOW
} from '../../support/streams.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('streams', () => {
  it('should finish sendAll when its last item uses the last available credit', async () => {
    const { user, link } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());

    // No delivery has taken place: only the initial credit is available.
    await stream.sendAll([7n]);
    await stream.sendAll([]);
    await stream.end(undefined);
    await exchange(link);
    await expect(response).resolves.toBe(7n);
  });

  it('should stop reading the iterable when a blocked sendAll is cancelled', async () => {
    const { user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const items = [1n, 2n, 3n].values();
    const pending = stream.sendAll(items);

    stream.cancel();
    await expect(response).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(pending).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    expect(items.next().value).toBe(3n);
  });

  it('should exclude time waiting for response credit during sendAll', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const link = new MemoryLink();
    const options = { ...NO_CHECKS, streamWindow: 1 };
    const user = new client.UserChannel(link.client, options);

    new provider.CalculatorChannel(link.provider, options).use(new BatchCounter());
    link.deliver();

    const stream = user.send(new client.Count({ to: 2 }));

    link.deliver();
    await vi.advanceTimersByTimeAsync(2000);
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 1 });
    link.deliver();
    await vi.advanceTimersByTimeAsync(0);
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 2 });
    await expect(stream.end()).resolves.toBe(3n);
  });

  it('should wake concurrent readers in order on the same inbox', async () => {
    const { user, link } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: 2 }));
    const reads = Promise.all([stream.next(), stream.next(), stream.next()]);

    await exchange(link);
    await expect(reads).resolves.toEqual([
      { done: false, value: 1 },
      { done: false, value: 2 },
      { done: true, value: undefined }
    ]);
  });

  it('should not send more credit when draining a completed response', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW }));

    await exchange(link);

    const batches = link.deliveredBatches.length;

    await expect(stream.end()).resolves.toBe(BigInt((WINDOW * (WINDOW + 1)) / 2));
    await exchange(link);
    expect(link.deliveredBatches).toHaveLength(batches);
  });

  it('should stream a response: its start, its items and its end', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: 3 }));

    await exchange(link);
    expect(await stream.start()).toBe(client.Phase.Active);

    const items: number[] = [];

    for await (const item of stream) items.push(item);
    expect(items).toEqual([1, 2, 3]);
    expect(await stream.end()).toBe(6n);
  });

  it('should send no more items than the receiver takes', async () => {
    const { link, user, counter } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);

    const before = counter.sentItems.length;
    const items = stream[Symbol.asyncIterator]();

    for (let itemCount = 0; itemCount < WINDOW / 2; itemCount++) await items.next();
    await exchange(link);
    expect(before).toBe(WINDOW);
    expect(counter.sentItems.length).toBe(WINDOW + WINDOW / 2);
  });

  it('should cancel a stream broken off before its end, which stops its handler', async () => {
    const { link, user, counter } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);
    for await (const item of stream) if (item === 2) break;
    await exchange(link);
    expect(counter.sentItems.at(-1)).toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
  });

  it('should respond to what a message streams after it', async () => {
    const { link, user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const sendTerms = (async () => {
      for (const term of [4n, 5n, 6n]) await stream.send(term);
      await stream.end(undefined);
    })();

    await exchange(link);
    await sendTerms;
    await exchange(link);
    await expect(response).resolves.toBe(15n);
  });

  it('should send all items of a response as the receiver takes them', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.client, STREAM_OPTIONS);

    new provider.CalculatorChannel(link.provider, STREAM_OPTIONS).use(new BatchCounter());
    await exchange(link);

    const to = WINDOW * 3;
    const stream = user.send(new client.Count({ to }));
    const items: number[] = [];
    const consumeItems = (async () => {
      for await (const item of stream) items.push(item);
    })();

    while (items.length < to) await exchange(link);
    await exchange(link);
    await consumeItems;
    expect(items).toEqual(Array.from({ length: to }, (_, index) => index + 1));
    expect(await stream.end()).toBe(BigInt((to * (to + 1)) / 2));
  });

  it('should send all items a message streams after it', async () => {
    const { link, user } = await createConnectedChannels();
    const count = WINDOW * 3;
    const { stream, response } = user.send(new client.Sum());
    const sendTerms = stream.sendAll(Array.from({ length: count }, () => 1n)).then(() => stream.end(undefined));

    for (let round = 0; round < 8; round++) await exchange(link);
    await sendTerms;
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(count));
  });

  it('should end the stream of a queued message once it is sent', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.client, NO_CHECKS);

    new provider.CalculatorChannel(link.provider, NO_CHECKS).use(new Counter());

    const { stream, response } = user.send(new client.Sum());
    const endResult = stream.end(undefined);

    await new Promise((resolve) => setTimeout(resolve, 0));
    await exchange(link);
    await endResult;
    await exchange(link);
    await expect(response).resolves.toBe(0n);
  });

  it('should wait for credit past its initial credit until the receiver grants more', async () => {
    const { link, user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());

    await stream.send(1n);

    let sendState = false;
    const pendingSend = stream.send(1n).then(() => (sendState = true));

    await Promise.resolve();

    const before = sendState;

    await exchange(link);
    await pendingSend;
    await stream.end(undefined);
    await exchange(link);
    expect(before).toBe(false);
    expect(sendState).toBe(true);
    await expect(response).resolves.toBe(2n);
  });

  it('should reject an item past the most that wait for credit', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const pendingWrites = Array.from({ length: 1 + 4096 }, () => stream.send(1n));
    const past = stream.send(1n);

    await expect(past).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    for (const send of pendingWrites) send.catch(() => undefined);
  });

  it('should end a stream after the items sent before its end, though they wait for credit', async () => {
    const { link, user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const sends = Array.from({ length: WINDOW + 3 }, () => stream.send(1n));
    const endResult = stream.end(undefined);

    await exchange(link);
    await Promise.all([...sends, endResult]);
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(WINDOW + 3));
  });

  it('should refuse to end a stream twice, or send after its end', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const endResult = stream.end(undefined);

    await expect(stream.end(undefined)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await expect(stream.send(1n)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await endResult;
  });

  it('should fail a handler that sends an item before the start its response declares', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.client, NO_CHECKS);

    new provider.CalculatorChannel(link.provider, NO_CHECKS).use(
      new (class extends provider.CalculatorRouter {
        override async handleCount(_message: provider.Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
          await stream.send(1);

          return 1n;
        }
      })()
    );
    await exchange(link);

    const stream = user.send(new client.Count({ to: 1 }));

    await exchange(link);
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.HandlerFailure));
  });

  it('should fail a stream whose connection ends', async () => {
    const { link, user, calculator } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);
    calculator.close();
    await exchange(link);

    const items: number[] = [];

    await expect(
      (async () => {
        for await (const item of stream) items.push(item);
      })()
    ).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    expect(items).toHaveLength(WINDOW);
  });
});
