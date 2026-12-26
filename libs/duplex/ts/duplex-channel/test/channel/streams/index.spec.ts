import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryPayloadCodec, type ResponseWriter } from '../../../src/index.js';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import * as client from '../../calculator.client.generated.js';
import { Phase } from '../../calculator.provider.generated.js';
import * as provider from '../../calculator.provider.generated.js';
import {
  addFrame,
  CONNECTION,
  createConnectedClient,
  createConnectedProvider,
  Delayer,
  logFrame,
  MemoryLink,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '../../support/channel.js';
import { encodeBody } from '../../support/frames.js';
import { addResponse, progressFrame } from '../../support/order.js';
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
  it('should_reject_a_response_item_sent_while_a_peer_close_aborts_another_request', async ({ onTestFinished }) => {
    const { scheduler, calculator, driver } = await createConnectedProvider();

    onTestFinished(() => driver.disconnect());

    const logs: string[] = [];
    let now = 0;
    let write: Promise<void> | undefined;
    const router = new (class extends Delayer {
      override handleLog(message: provider.Log): void {
        logs.push(message.text);
        now += 2;
      }

      override handleCount(_message: provider.Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
        stream.start(Phase.Active);

        return new Promise((resolve) => {
          this.delayedRequests[0]!.signal.addEventListener('abort', () => {
            write = stream.send(77);
            resolve(1n);
          });
        });
      }
    })();

    vi.spyOn(scheduler, 'getTime').mockImplementation(() => now);
    calculator.use(router);
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), {
      kind: FrameKind.Message,
      typeId: client.Count.id,
      id: 1,
      body: encodeBody(new client.Count({ to: 1 }))
    });
    await settle();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([{ kind: FrameKind.ResponseStart, id: 1 }]);

    driver.deliver(Role.Provider, CONNECTION, logFrame('first'), logFrame('second'), {
      kind: FrameKind.Close,
      reason: ErrorCode.Denial
    });
    expect(logs).toEqual(['first']);
    await expect(write).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.Denial));
    router.delayedRequests[0]!.respond(3n);
    await waitForSettlement();
    expect(logs).toEqual(['first', 'second']);
    expect(driver.take().flatMap(({ frames }) => frames.map(({ kind }) => kind))).toEqual([FrameKind.Listen]);
  });

  it('should_discard_a_message_item_before_dispatching_a_peer_close', async () => {
    const codec = new BinaryPayloadCodec();
    const { scheduler, user, driver } = await createConnectedClient({ ...NO_CHECKS, codec });
    const { response, stream } = user.send(new client.Sum());
    const progress = vi.fn();
    let now = 0;

    vi.spyOn(scheduler, 'getTime').mockImplementation(() => now);
    user.use(
      new (class extends client.UserRouter {
        override handleProgress(): void {
          now += 2;
          progress();
        }
      })()
    );
    await settle();
    driver.take();

    const encode = codec.encodeSegment.bind(codec);

    vi.spyOn(codec, 'encodeSegment').mockImplementationOnce((...args) => {
      encode(...args);
      driver.deliver(Role.Client, CONNECTION, progressFrame(), progressFrame(), {
        kind: FrameKind.Close,
        reason: ErrorCode.Denial
      });
      expect(progress).toHaveBeenCalledOnce();
    });

    const error = ChannelError.createChannelEnd(ErrorCode.Denial);

    await Promise.all([expect(response).rejects.toEqual(error), expect(stream.send(3n)).rejects.toEqual(error)]);
    await waitForSettlement();
    expect(progress).toHaveBeenCalledTimes(2);
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it('should_discard_a_message_item_after_a_reply_during_encoding', async () => {
    const codec = new BinaryPayloadCodec();
    const { user, driver } = await createConnectedClient({ ...NO_CHECKS, codec });
    const { response, stream } = user.send(new client.Sum());

    await settle();
    driver.take();

    const encode = codec.encodeSegment.bind(codec);

    vi.spyOn(codec, 'encodeSegment').mockImplementationOnce((...args) => {
      encode(...args);
      driver.deliver(Role.Client, CONNECTION, addResponse());
    });

    const write = expect(stream.send(3n)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    await expect(response).resolves.toBe(3n);
    await write;
    await waitForSettlement();
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it('should_discard_a_response_item_after_a_cancel_during_encoding', async () => {
    const codec = new BinaryPayloadCodec();
    const { calculator, driver } = await createConnectedProvider({ ...NO_CHECKS, codec });
    const counter = new Counter();
    const encode = codec.encodeSegment.bind(codec);

    calculator.use(counter);
    vi.spyOn(codec, 'encodeSegment')
      .mockImplementationOnce(encode)
      .mockImplementationOnce((...args) => {
        encode(...args);
        driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
      });
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Message,
      typeId: client.Count.id,
      id: 0,
      body: encodeBody(new client.Count({ to: 1 }))
    });
    await waitForSettlement();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([
      { kind: FrameKind.ResponseStart, id: 0 },
      { kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }
    ]);
    expect(counter.sentItems).toEqual([ChannelError.reject(ErrorCode.Cancellation)]);
    driver.disconnect();
  });

  it('should_complete_send_all_when_the_last_item_exhausts_credit', async () => {
    const { user, link } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());

    // No delivery has taken place: only the initial credit is available.
    await stream.sendAll([7n]);
    await stream.sendAll([]);
    await stream.end(undefined);
    await exchange(link);
    await expect(response).resolves.toBe(7n);
  });

  it('should_stop_iterating_when_blocked_send_all_is_cancelled', async () => {
    const { user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const items = [1n, 2n, 3n].values();
    const pending = stream.sendAll(items);

    stream.cancel();
    await expect(response).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(pending).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    expect(items.next().value).toBe(3n);
  });

  it('should_exclude_response_credit_waits_from_the_send_all_timeout', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const link = new MemoryLink();
    const options = { ...NO_CHECKS, streamWindow: 1 };
    const user = new client.UserChannel(link.clientTransport, options);

    new provider.CalculatorChannel(link.providerTransport, options).use(new BatchCounter());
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

  it('should_wake_concurrent_inbox_readers_in_order', async () => {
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

  it('should_skip_credit_when_draining_a_completed_response', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW }));

    await exchange(link);

    const batches = link.deliveredBatches.length;

    await expect(stream.end()).resolves.toBe(BigInt((WINDOW * (WINDOW + 1)) / 2));
    await exchange(link);
    expect(link.deliveredBatches).toHaveLength(batches);
  });

  it('should_deliver_response_start_items_and_end_in_order', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: 3 }));

    await exchange(link);
    expect(await stream.start()).toBe(client.Phase.Active);

    const items: number[] = [];

    for await (const item of stream) items.push(item);
    expect(items).toEqual([1, 2, 3]);
    expect(await stream.end()).toBe(6n);
  });

  it('should_limit_response_items_to_the_window_plus_consumed_items', async () => {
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

  it('should_preserve_credit_after_partial_consumption', async () => {
    const { link, user, counter } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);
    await stream.next();
    await exchange(link);

    // One item is too few for another grant, but counts towards the next one.
    const afterOne = counter.sentItems.length;

    for (let itemCount = 1; itemCount < WINDOW / 2; itemCount++) await stream.next();
    await exchange(link);
    expect(afterOne).toBe(WINDOW);
    expect(counter.sentItems).toHaveLength(WINDOW + WINDOW / 2);
  });

  it('should_cancel_the_stream_and_handler_on_early_iteration_exit', async () => {
    const { link, user, counter } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);
    for await (const item of stream) if (item === 2) break;
    await exchange(link);
    expect(counter.sentItems.at(-1)).toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
  });

  it('should_respond_to_streamed_request_items', async () => {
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

  it('should_send_all_response_items_as_the_receiver_consumes_them', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.clientTransport, STREAM_OPTIONS);

    new provider.CalculatorChannel(link.providerTransport, STREAM_OPTIONS).use(new BatchCounter());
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

  it('should_send_all_request_items_across_multiple_windows', async () => {
    const { link, user } = await createConnectedChannels();
    const count = WINDOW * 3;
    const { stream, response } = user.send(new client.Sum());
    const sendTerms = stream.sendAll(Array.from({ length: count }, () => 1n)).then(() => stream.end(undefined));

    for (let round = 0; round < 8; round++) await exchange(link);
    await sendTerms;
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(count));
  });

  it('should_end_a_queued_request_stream_after_send', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.clientTransport, NO_CHECKS);

    new provider.CalculatorChannel(link.providerTransport, NO_CHECKS).use(new Counter());

    const { stream, response } = user.send(new client.Sum());
    const endResult = stream.end(undefined);

    await new Promise((resolve) => setTimeout(resolve, 0));
    await exchange(link);
    await endResult;
    await exchange(link);
    await expect(response).resolves.toBe(0n);
  });

  it('should_wait_for_more_credit_after_exhausting_initial_credit', async () => {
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

  it('should_reject_items_above_the_credit_wait_queue_limit', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const pendingWrites = Array.from({ length: 1 + 4096 }, () => stream.send(1n));
    const past = stream.send(1n);

    await expect(past).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    for (const send of pendingWrites) send.catch(() => undefined);
  });

  it('should_defer_stream_end_until_items_waiting_for_credit_are_sent', async () => {
    const { link, user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const sends = Array.from({ length: WINDOW + 3 }, () => stream.send(1n));
    const endResult = stream.end(undefined);

    await exchange(link);
    await Promise.all([...sends, endResult]);
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(WINDOW + 3));
  });

  it('should_reject_duplicate_stream_end_and_writes_after_end', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const endResult = stream.end(undefined);

    await expect(stream.end(undefined)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await expect(stream.send(1n)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await endResult;
  });

  it('should_fail_handlers_that_send_items_before_response_start', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.clientTransport, NO_CHECKS);

    new provider.CalculatorChannel(link.providerTransport, NO_CHECKS).use(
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

  it('should_fail_streams_on_connection_loss', async () => {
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
