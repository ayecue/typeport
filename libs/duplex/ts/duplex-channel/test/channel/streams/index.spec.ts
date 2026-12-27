import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryPayloadCodec, type ResponseWriter, type RouteContext } from '../../../src/index.js';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { IncomingFlow } from '../../../src/flows/inbound/flow.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Phase } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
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
} from '@typeport/duplex-test-support/harness/channel';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { interruptFrameCopy } from '../../support/transport/encoding.js';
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
  it('should reject a response item sent while a peer close aborts another request', async ({ onTestFinished }) => {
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

  it('should discard a message item before dispatching a peer close', async () => {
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

  it.each(['encoding', 'publication'])(
    'should report the disconnect that revokes a stream write during %s',
    async (step) => {
      const codec = new BinaryPayloadCodec();
      const { user, driver } = await createConnectedClient({ ...NO_CHECKS, codec });
      const { response, stream } = user.send(new client.Sum());

      await settle();
      driver.take();

      const encode = codec.encodeSegment.bind(codec);

      vi.spyOn(codec, 'encodeSegment').mockImplementationOnce((...args) => {
        encode(...args);
        if (step === 'encoding') return driver.disconnect();

        interruptFrameCopy(args[3], () => driver.disconnect());
      });

      const error = ChannelError.createChannelEnd(ErrorCode.ConnectionLoss);

      await Promise.all([expect(response).rejects.toEqual(error), expect(stream.send(3n)).rejects.toEqual(error)]);
      expect(driver.take()).toEqual([]);
    }
  );

  it.each(['admission', 'encoding'])('should discard a message item after a reply during %s', async (step) => {
    const codec = new BinaryPayloadCodec();
    const { user, driver } = await createConnectedClient({ ...NO_CHECKS, codec });
    const { response, stream } = user.send(new client.Sum());

    await settle();
    driver.take();

    const encode = codec.encodeSegment.bind(codec);
    const encodeSegment = vi.spyOn(codec, 'encodeSegment');
    const reply = () => driver.deliver(Role.Client, CONNECTION, addResponse());

    if (step === 'admission') {
      vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
        reply();

        return driver.queuedBytes;
      });
    } else {
      encodeSegment.mockImplementationOnce((...args) => {
        encode(...args);
        reply();
      });
    }

    const write = expect(stream.send(3n)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));

    await expect(response).resolves.toBe(3n);
    await write;
    expect(encodeSegment).toHaveBeenCalledTimes(step === 'admission' ? 0 : 1);
    await waitForSettlement();
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it.each(['encoding', 'publication'])('should discard a response item after a cancel during %s', async (step) => {
    const codec = new BinaryPayloadCodec();
    const { calculator, driver } = await createConnectedProvider({ ...NO_CHECKS, codec });
    const counter = new Counter();
    const encode = codec.encodeSegment.bind(codec);

    calculator.use(counter);
    vi.spyOn(codec, 'encodeSegment')
      .mockImplementationOnce(encode)
      .mockImplementationOnce((...args) => {
        encode(...args);

        const cancel = () => driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });

        if (step === 'encoding') return cancel();

        interruptFrameCopy(args[3], cancel);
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

  it('should complete send all when the last item exhausts credit', async () => {
    const { user, link } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());

    // No delivery has taken place: only the initial credit is available.
    await stream.sendAll([7n]);
    await stream.sendAll([]);
    await stream.end(undefined);
    await exchange(link);
    await expect(response).resolves.toBe(7n);
  });

  it('should stop iterating when blocked send all is cancelled', async () => {
    const { user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const items = [1n, 2n, 3n].values();
    const pending = stream.sendAll(items);

    stream.cancel();
    await expect(response).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(pending).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    expect(items.next().value).toBe(3n);
  });

  it('should time out from the last item when the iterator continues working after its final yield', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const link = new MemoryLink();
    const user = new client.UserChannel(link.clientTransport, STREAM_OPTIONS);
    const calculator = new provider.CalculatorChannel(link.providerTransport, STREAM_OPTIONS);
    const abort = vi.fn();
    const items = function* () {
      yield 1;
      vi.advanceTimersByTime(900);
      yield 2;
      vi.advanceTimersByTime(600);
    };

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override async handleCount(
          _message: provider.Count,
          stream: ResponseWriter<Phase, number>,
          _next: unknown,
          context: RouteContext
        ): Promise<bigint> {
          context.signal.addEventListener('abort', abort);
          stream.start(Phase.Active);
          await stream.sendAll(items());

          return new Promise(() => undefined);
        }
      })()
    );
    link.deliver();

    const stream = user.send(new client.Count({ to: 2 }));

    link.deliver();
    await vi.advanceTimersByTimeAsync(0);
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 1 });
    await expect(stream.next()).resolves.toEqual({ done: false, value: 2 });
    vi.advanceTimersByTime(399);
    expect(abort).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(abort).toHaveBeenCalledOnce();
    link.deliver();
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Timeout));
  });

  it('should skip a request cancelled by another timeout in the same pass', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const { calculator, driver } = await createConnectedProvider();
    const deadlines = vi.spyOn(IncomingFlow.prototype, 'handleDeadline');
    const signals: AbortSignal[] = [];

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleCount(
          _message: provider.Count,
          _writer: ResponseWriter<Phase, number>,
          _next: unknown,
          context: RouteContext
        ): Promise<bigint> {
          signals.push(context.signal);

          return new Promise(() => undefined);
        }
      })()
    );

    const frames = [0, 1].map((id) => ({
      kind: FrameKind.Message as const,
      typeId: client.Count.id,
      id,
      body: encodeBody(new client.Count({ to: 1 }))
    }));

    driver.deliver(Role.Provider, CONNECTION, ...frames);
    await settle();
    expect(signals).toHaveLength(2);
    signals[0]!.addEventListener('abort', () => {
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 1 });
    });
    vi.advanceTimersByTime(1000);
    expect(signals[1]!.aborted).toBe(true);
    expect(deadlines).toHaveBeenCalledOnce();
    expect(vi.getTimerCount()).toBe(0);
    driver.disconnect();
  });

  it('should suspend the timer until credit permits the last pending response item', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const link = new MemoryLink();
    const options = { ...NO_CHECKS, streamWindow: 1 };
    const user = new client.UserChannel(link.clientTransport, options);
    const calculator = new provider.CalculatorChannel(link.providerTransport, options);
    const abort = vi.fn();

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override async handleCount(
          _message: provider.Count,
          writer: ResponseWriter<Phase, number>,
          _next: unknown,
          context: RouteContext
        ): Promise<bigint> {
          context.signal.addEventListener('abort', abort);
          writer.start(Phase.Active);
          await writer.send(1);
          await Promise.all([writer.send(2), writer.send(3), writer.send(4)]);

          return new Promise(() => undefined);
        }
      })()
    );
    link.deliver();

    const stream = user.send(new client.Count({ to: 4 }));

    link.deliver();
    await vi.advanceTimersByTimeAsync(200);
    await expect(stream.next()).resolves.toEqual({ done: false, value: 1 });
    link.deliver();
    await vi.advanceTimersByTimeAsync(999);
    expect(vi.getTimerCount()).toBe(1);
    vi.advanceTimersByTime(1);
    expect(vi.getTimerCount()).toBe(0);
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 2 });
    link.deliver();
    await vi.advanceTimersByTimeAsync(1500);
    expect(vi.getTimerCount()).toBe(0);
    expect(abort).not.toHaveBeenCalled();
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 3 });
    link.deliver();
    await vi.advanceTimersByTimeAsync(999);
    expect(abort).not.toHaveBeenCalled();
    link.deliver();
    await expect(stream.next()).resolves.toEqual({ done: false, value: 4 });
    vi.advanceTimersByTime(1);
    expect(abort).toHaveBeenCalledOnce();
    link.deliver();
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Timeout));
  });

  it('should exclude response credit waits from the send all timeout', async () => {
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

  it('should wake concurrent inbox readers in order', async () => {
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

  it('should skip credit when draining a completed response', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW }));

    await exchange(link);

    const batches = link.deliveredBatches.length;

    await expect(stream.end()).resolves.toBe(BigInt((WINDOW * (WINDOW + 1)) / 2));
    await exchange(link);
    expect(link.deliveredBatches).toHaveLength(batches);
  });

  it('should deliver response start items and end in order', async () => {
    const { link, user } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: 3 }));

    await exchange(link);
    expect(await stream.start()).toBe(client.Phase.Active);

    const items: number[] = [];

    for await (const item of stream) items.push(item);
    expect(items).toEqual([1, 2, 3]);
    expect(await stream.end()).toBe(6n);
  });

  it('should limit response items to the window plus consumed items', async () => {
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

  it('should preserve credit after partial consumption', async () => {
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

  it('should cancel the stream and handler on early iteration exit', async () => {
    const { link, user, counter } = await createConnectedChannels();
    const stream = user.send(new client.Count({ to: WINDOW * 4 }));

    await exchange(link);
    for await (const item of stream) if (item === 2) break;
    await exchange(link);
    expect(counter.sentItems.at(-1)).toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await expect(stream.end()).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
  });

  it('should respond to streamed request items', async () => {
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

  it('should send all response items as the receiver consumes them', async () => {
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

  it('should send all request items across multiple windows', async () => {
    const { link, user } = await createConnectedChannels();
    const count = WINDOW * 3;
    const { stream, response } = user.send(new client.Sum());
    const sendTerms = stream.sendAll(Array.from({ length: count }, () => 1n)).then(() => stream.end(undefined));

    for (let round = 0; round < 8; round++) await exchange(link);
    await sendTerms;
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(count));
  });

  it('should end a queued request stream after send', async () => {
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

  it('should wait for more credit after exhausting initial credit', async () => {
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

  it('should reject items above the credit wait queue limit', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const pendingWrites = Array.from({ length: 1 + 4096 }, () => stream.send(1n));
    const past = stream.send(1n);

    await expect(past).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    for (const send of pendingWrites) send.catch(() => undefined);
  });

  it('should defer stream end until items waiting for credit are sent', async () => {
    const { link, user } = await createConnectedChannels();
    const { stream, response } = user.send(new client.Sum());
    const sends = Array.from({ length: WINDOW + 3 }, () => stream.send(1n));
    const endResult = stream.end(undefined);

    await exchange(link);
    await Promise.all([...sends, endResult]);
    await exchange(link);
    await expect(response).resolves.toBe(BigInt(WINDOW + 3));
  });

  it('should reject duplicate stream end and writes after end', async () => {
    const { user } = await createConnectedChannels();
    const { stream } = user.send(new client.Sum());
    const endResult = stream.end(undefined);

    await expect(stream.end(undefined)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await expect(stream.send(1n)).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
    await endResult;
  });

  it('should fail handlers that send items before response start', async () => {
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

  it('should fail streams on connection loss', async () => {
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
