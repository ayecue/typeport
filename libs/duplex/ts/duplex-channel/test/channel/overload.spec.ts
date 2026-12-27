import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { NO_CONNECTION } from '@typeport/duplex-transport/endpoint';
import type { NextHandler, RouteContext } from '../../src/index.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  addFrame,
  Adder,
  CONNECTION,
  createConnectedClient,
  createConnectedProvider,
  createMemoryTransport,
  createProgress,
  createProvider,
  HEALTH_CHECK,
  Logger,
  logFrame,
  MemoryDriver,
  NO_CHECKS,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import {
  createCreditFrame,
  createEndFrame,
  createItemFrame,
  createProgressFrame,
  createSumFrame,
  createTermFrame
} from '../support/channel/calculator.js';
import {
  advanceToRetry,
  CAPACITY_RETRY_MS,
  createStalledProvider,
  DeferredSummer,
  MAX_BUFFERED_BYTES,
  StalledDriver,
  takeNonListenFrames as takeFrames
} from '../support/channel/capacity.js';
import { encodeFrame, encodeHex } from '@typeport/duplex-test-support/harness/frames';
import { addResponse } from '../support/order.js';
import { Counter, STREAM_OPTIONS, WINDOW } from '../support/streams.js';

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

describe('a channel over an overloaded transport', () => {
  it('should complete drain on request withdrawal', async () => {
    const { driver, transport, scheduler } = createMemoryTransport();
    const user = new client.UserChannel(transport, NO_CHECKS);
    const controller = new AbortController();

    await settle();
    driver.take();

    const request = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    const done = vi.fn();
    const drain = transport.drain().then(done);
    const retry = vi.spyOn(scheduler, 'scheduleTimeout');

    await settle();
    expect(done).not.toHaveBeenCalled();
    controller.abort();
    await expect(request).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await advanceToRetry();
    expect(done).toHaveBeenCalledOnce();
    expect(retry).not.toHaveBeenCalled();
    expect(driver.take()).toEqual([]);
    await drain;
  });

  it('should resume notifications after request cancellation', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();

    calculator.use(logger, new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), logFrame('later'));
    expect(logger.loggedTexts).toEqual([]);
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();
    expect(logger.loggedTexts).toEqual(['later']);
    driver.disconnect();
  });

  it('should send open once when capacity changes', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);

    try {
      vi.spyOn(driver, 'getQueuedBytes').mockReturnValueOnce(0).mockReturnValueOnce(MAX_BUFFERED_BYTES);
      await settle();
      await advanceToRetry();
      expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Open }]);
    } finally {
      user.close();
      driver.disconnect();
    }
  });

  it('should send the final close when capacity changes', async () => {
    const { driver, user } = await createConnectedClient();

    try {
      vi.spyOn(driver, 'getQueuedBytes').mockReturnValueOnce(0).mockReturnValueOnce(MAX_BUFFERED_BYTES);
      user.close();
      await advanceToRetry();
      expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Close, reason: ErrorCode.ClosedChannel }]);
    } finally {
      driver.disconnect();
    }
  });

  it('should ignore a repeat during the refusal capacity check', async () => {
    const { driver, calculator } = await createProvider();
    const request = open();

    if (request.kind !== FrameKind.Open) throw new Error('Expected Open');

    try {
      vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
        driver.deliver(Role.Provider, NO_CONNECTION, request);

        return 0;
      });
      driver.deliver(Role.Provider, NO_CONNECTION, {
        ...request,
        protocol: { major: request.protocol.major + 1, minor: 0 }
      });
      await settle();
      expect(takeFrames(driver)).toMatchObject([
        { kind: FrameKind.Refuse, id: request.id, reason: ErrorCode.VersionMismatch }
      ]);
      expect(calculator.connection).toBeUndefined();
    } finally {
      driver.disconnect();
    }
  });

  it('should retry version refusal once for repeated open frames', async () => {
    const { driver } = await createProvider();
    const request = open();

    if (request.kind !== FrameKind.Open) throw new Error('Expected Open');

    const incompatible = { ...request, protocol: { major: request.protocol.major + 1, minor: 0 } };

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, NO_CONNECTION, incompatible, incompatible);
    await advanceToRetry();
    expect(takeFrames(driver)).toEqual([]);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await settle();
    expect(takeFrames(driver)).toEqual([
      expect.objectContaining({ kind: FrameKind.Refuse, id: request.id, reason: ErrorCode.VersionMismatch })
    ]);
    driver.disconnect();
  });

  it('should retry only listen after remote close', async () => {
    const { scheduler, driver } = await createConnectedProvider();
    const timers = vi.spyOn(scheduler, 'scheduleTimeout');

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.Denial });
    await settle();
    expect(driver.take()).toEqual([]);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual([{ kind: FrameKind.Listen }]);
    timers.mockClear();
    await vi.advanceTimersByTimeAsync(CAPACITY_RETRY_MS * 3);
    expect(timers).not.toHaveBeenCalled();
    driver.disconnect();
  });

  it('should cancel the pending retry when listen triggers open', async () => {
    const { driver, transport, scheduler } = createMemoryTransport();
    const timers = vi.spyOn(scheduler, 'scheduleTimeout');

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    new client.UserChannel(transport, NO_CHECKS);
    await settle();
    expect(timers).toHaveBeenCalledOnce();
    driver.queuedBytes--;
    driver.deliver(Role.Client, NO_CONNECTION, { kind: FrameKind.Listen });
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames.map((frame) => frame.kind))).toEqual([FrameKind.Open]);
    timers.mockClear();
    await advanceToRetry();
    expect(timers).not.toHaveBeenCalled();
    driver.disconnect();
  });

  it('should cancel handshake retries on local close', async () => {
    const { driver, transport, scheduler } = createMemoryTransport();
    const timers = vi.spyOn(scheduler, 'scheduleTimeout');

    driver.queuedBytes = MAX_BUFFERED_BYTES;

    const user = new client.UserChannel(transport, NO_CHECKS);

    await settle();
    expect(timers).toHaveBeenCalledOnce();
    user.close();
    timers.mockClear();
    await advanceToRetry();
    expect(timers).not.toHaveBeenCalled();
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it('should include deferred responses in drain', async () => {
    const { driver, transport, calculator } = await createConnectedProvider();
    let respond!: (value: bigint) => void;
    const result = new Promise<bigint>((resolve) => {
      respond = resolve;
    });

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd() {
          return result;
        }
      })()
    );
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    respond(3n);
    await settle();

    const done = vi.fn();
    const drain = transport.drain().then(done);

    await settle();
    expect(done).not.toHaveBeenCalled();
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await drain;
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should count cancelled requests until dispatch', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 2 } });

    calculator.use(new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), addFrame(1, 1n, 2n));
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 1 });
    driver.deliver(Role.Provider, CONNECTION, addFrame(2, 1n, 2n));
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.Failure, id: 1, code: ErrorCode.Cancellation },
      { kind: FrameKind.Failure, id: 2, code: ErrorCode.Overload },
      addResponse()
    ]);
    driver.deliver(Role.Provider, CONNECTION, addFrame(3, 1n, 2n));
    await settle();
    expect(takeFrames(driver)).toEqual([{ ...addResponse(), id: 3 }]);
  });

  it('should bound notifications behind a stalled request', async () => {
    const { driver, calculator, transport } = await createConnectedProvider(
      { ...NO_CHECKS, limits: { readyItems: 2 } },
      { metrics: collectTransportMetrics }
    );
    const metrics = getTransportMetrics(transport)!;

    expect(metrics.read().readyDispatchWork).toBe(0);
    calculator.use(new Logger());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), logFrame('one'));
    expect(calculator.closeReason).toBeUndefined();
    expect(metrics.read().readyDispatchWork).toBe(2);
    for (let i = 0; i < 10000; i++) driver.deliver(Role.Provider, CONNECTION, logFrame('two'));
    expect(metrics.read().readyDispatchWork).toBeLessThanOrEqual(2);
    expect(calculator.closeReason).toBe(ErrorCode.Overload);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(metrics.read().readyDispatchWork).toBe(0);
  });

  it('should allow concurrent response middleware', async () => {
    const { driver, calculator } = await createConnectedProvider();
    let release!: () => void;
    const blocked = new Promise<void>((resolve) => {
      release = resolve;
    });
    let started = 0;

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override async handleAdd(_m: provider.Add, _next: NextHandler<bigint>, context: RouteContext) {
          const first = started++ === 0;
          const value = await context.respondWith(() => 3n);

          if (first) await blocked;

          return value;
        }
      })()
    );
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), addFrame(1, 1n, 2n));
    await vi.advanceTimersByTimeAsync(0);
    expect(takeFrames(driver)).toEqual([{ ...addResponse(), id: 1 }]);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should release response builders without retry timers', async () => {
    const { scheduler, driver, calculator } = await createConnectedProvider();
    const retry = vi.spyOn(scheduler, 'scheduleTimeout');
    let built = 0;

    scheduler.getTime = () => 0;
    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd(_m: provider.Add, _next: NextHandler<bigint>, context: RouteContext) {
          return context.respondWith(() => {
            built++;

            return 3n;
          });
        }
      })()
    );
    driver.deliver(Role.Provider, CONNECTION, ...Array.from({ length: 100 }, (_, id) => addFrame(id, 1n, 2n)));
    await vi.advanceTimersByTimeAsync(0);
    expect(built).toBe(100);
    expect(retry).not.toHaveBeenCalled();
    expect(takeFrames(driver)).toHaveLength(100);
  });

  it('should dispatch prior notifications and cancel unstarted requests before ID reuse', async () => {
    const { scheduler, driver, calculator } = await createConnectedProvider();
    const logger = new Logger();
    let now = 0;

    calculator.use(logger);
    calculator.use(new Adder());
    vi.spyOn(scheduler, 'getTime').mockImplementation(() => now++);
    driver.deliver(Role.Provider, CONNECTION, logFrame('first'), logFrame('previous'), addFrame(0, 3n, 4n));
    expect(logger.loggedTexts).toEqual(['first']);
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    driver.deliver(Role.Provider, CONNECTION, logFrame('before ack'), addFrame(0, 5n, 6n));
    await vi.advanceTimersByTimeAsync(20);
    expect(logger.loggedTexts).toEqual(['first', 'previous']);
    expect(takeFrames(driver)).toEqual([ack()]);
    driver.deliver(Role.Provider, CONNECTION, logFrame('current'), addFrame(0, 1n, 2n));
    await vi.advanceTimersByTimeAsync(20);
    expect(logger.loggedTexts).toEqual(['first', 'previous', 'current']);
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should isolate duplicate open reassembly', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();
    const notification = encodeFrame(logFrame('in progress'));
    const handshake = encodeFrame(open());

    calculator.use(logger);
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Fragment,
      ends: false,
      bytes: encodeHex(notification.subarray(0, 5))
    });
    driver.deliver(
      Role.Provider,
      NO_CONNECTION,
      { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(handshake.subarray(0, 5)) },
      { kind: FrameKind.Fragment, ends: true, bytes: encodeHex(handshake.subarray(5)) }
    );
    await settle();
    expect(takeFrames(driver)).toEqual([ack()]);
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Fragment,
      ends: true,
      bytes: encodeHex(notification.subarray(5))
    });
    await settle();
    expect(logger.loggedTexts).toEqual(['in progress']);
  });

  it('should ignore oversized duplicate requests', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, maxMessage: 64 });

    calculator.use(new Adder());
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), {
      kind: FrameKind.Message,
      typeId: client.Add.id,
      id: 0,
      body: '00'.repeat(128)
    });
    await settle();
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should ignore oversized frames for other connections', async () => {
    const { driver, user } = await createConnectedClient({ ...NO_CHECKS, maxMessage: 64 });
    const reply = user.send(new client.Add({ a: 1n, b: 2n }));

    await settle();
    driver.take();

    const bytes = encodeFrame(createProgressFrame(0));

    driver.deliver(
      Role.Client,
      CONNECTION + 1,
      { kind: FrameKind.ResponseEnd, id: 0, body: '00'.repeat(128) },
      { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(bytes.subarray(0, 8)) }
    );
    driver.deliver(Role.Client, NO_CONNECTION, {
      kind: FrameKind.Fragment,
      ends: false,
      bytes: encodeHex(bytes.subarray(0, 8))
    });
    driver.deliver(Role.Client, CONNECTION, addResponse());
    await expect(reply).resolves.toBe(3n);
  });

  it.each([FrameKind.ResponseEnd, FrameKind.Failure] as const)(
    'should release the exchange after oversized final response frame %s',
    async (kind) => {
      const { driver, user } = await createConnectedClient({
        ...NO_CHECKS,
        maxMessage: 64,
        limits: { pendingItems: 1 }
      });
      const message = new client.Add({ a: 1n, b: 2n });
      const frame = { kind, id: 0, code: undefined, body: '00'.repeat(128) };

      for (const fragmented of [false, true]) {
        const reply = user.send(message);

        await settle();
        expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
        if (fragmented) {
          const bytes = encodeFrame(frame);

          driver.deliver(Role.Client, CONNECTION, {
            kind: FrameKind.Fragment,
            ends: false,
            bytes: encodeHex(bytes.subarray(0, 32))
          });
          driver.deliver(Role.Client, CONNECTION, {
            kind: FrameKind.Fragment,
            ends: true,
            bytes: encodeHex(bytes.subarray(32))
          });
        } else driver.deliver(Role.Client, CONNECTION, frame);
        await expect(reply).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
      }

      const reply = user.send(message);

      await settle();
      expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
      driver.deliver(Role.Client, CONNECTION, addResponse());
      await expect(reply).resolves.toBe(3n);
    }
  );

  it('should defer connection acceptance under load', async () => {
    const { driver, calculator } = await createProvider();
    const acceptedIds: number[] = [];

    calculator.subscribeAck(({ id }) => acceptedIds.push(id));
    calculator.send(createProgress('notification 0'));
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();

    const acceptedDuringOverload = [...acceptedIds];

    driver.queuedBytes = 0;
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();
    await advanceToRetry();

    expect(acceptedDuringOverload).toEqual([]);
    expect(acceptedIds).toEqual([CONNECTION]);
    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0)]);
  });

  it('should preserve notification order after overload', async () => {
    const { driver, calculator } = await createStalledProvider(200);
    const indexes = Array.from({ length: 10 }, (_, index) => index);

    for (const index of indexes) calculator.send(createProgress(`notification ${index}`));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    expect(() => calculator.send(createProgress('notification 10'))).toThrow(ChannelError.reject(ErrorCode.Overload));
    driver.resumePeer();
    calculator.send(createProgress('notification 11'));
    await advanceToRetry();

    expect(framesDuringOverload.length).toBeGreaterThan(1);
    expect(framesDuringOverload.length).toBeLessThan(11);
    expect([...framesDuringOverload, ...takeFrames(driver)]).toEqual([
      ack(),
      ...[...indexes, 11].map((index) => createProgressFrame(index))
    ]);
  });

  it('should resume queued requests after overload', async () => {
    const { driver, calculator } = await createStalledProvider(1);

    calculator.send(createProgress('notification 0'));

    const confirmation = calculator.send(new provider.Confirm({ question: 'continue?' }));

    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    driver.resumePeer();
    await advanceToRetry();

    const request = takeFrames(driver).at(-1);

    expect(request).toMatchObject({ kind: FrameKind.Message, typeId: provider.Confirm.id });
    calculator.close();
    await expect(confirmation).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
  });

  it('should skip queued notifications above the message limit', async () => {
    const { driver, calculator } = await createProvider({ ...NO_CHECKS, maxMessage: 1024 });

    calculator.send(createProgress('notification 0'));
    calculator.send(createProgress('x'.repeat(2048)));
    calculator.send(createProgress('notification 1'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0), createProgressFrame(1)]);
  });

  it('should discard queued notifications on channel close', async () => {
    const { driver, calculator } = await createStalledProvider(1);

    calculator.send(createProgress('notification 0'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    driver.resumePeer();
    calculator.send(createProgress('notification 1'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([ack()]);
    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(1)]);
  });

  it('should queue messages until ack', async () => {
    const { driver, calculator } = await createProvider();

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    calculator.send(createProgress('notification 0'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    calculator.send(createProgress('notification 1'));
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0), createProgressFrame(1)]);
  });

  it('should grant initial credit after overload', async () => {
    const driver = new StalledDriver();
    const user = new client.UserChannel(startTransport(driver), STREAM_OPTIONS);

    await settle();
    driver.take();

    const stream = user.send(new client.Count({ to: 3 }));

    user.send(new client.Log({ text: 'log' }));
    driver.queuedBytes = MAX_BUFFERED_BYTES - 1;
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.resumePeer();
    await advanceToRetry();

    expect(framesDuringOverload).toMatchObject([{ kind: FrameKind.Message, typeId: client.Count.id, id: 0 }]);
    expect(takeFrames(driver)).toEqual([createCreditFrame(WINDOW - 1), logFrame('log')]);
    stream.cancel();
  });

  it('should resume credit replenishment', async () => {
    const { driver, user } = await createConnectedClient(STREAM_OPTIONS);
    const stream = user.send(new client.Count({ to: WINDOW }));
    const items: number[] = [];

    await settle();
    driver.take();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(
      Role.Client,
      CONNECTION,
      ...Array.from({ length: WINDOW / 2 }, (_, index) => createItemFrame(index + 1))
    );
    while (items.length < WINDOW / 2) items.push((await stream.next()).value!);
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(items).toHaveLength(WINDOW / 2);
    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toContainEqual(createCreditFrame(WINDOW / 2));
  });

  it.each(['direct', 'deferred'])('should skip a %s cancellation once the peer responds', async (mode) => {
    const { driver, user } = await createConnectedClient();
    const controller = new AbortController();
    const sum = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await settle();
    driver.take();
    if (mode === 'deferred') driver.queuedBytes = MAX_BUFFERED_BYTES;
    else
      vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
        driver.deliver(Role.Client, CONNECTION, addResponse());

        return 0;
      });
    controller.abort();
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    if (mode === 'deferred') driver.deliver(Role.Client, CONNECTION, addResponse());
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should skip response credit when the capacity check ends the stream', async () => {
    const { driver, user } = await createConnectedClient(STREAM_OPTIONS);
    const stream = user.send(new client.Count({ to: WINDOW }));

    await settle();
    driver.take();
    driver.deliver(
      Role.Client,
      CONNECTION,
      ...Array.from({ length: WINDOW / 2 }, (_, index) => createItemFrame(index + 1))
    );
    vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      driver.deliver(Role.Client, CONNECTION, {
        kind: FrameKind.Failure,
        id: 0,
        code: ErrorCode.Cancellation,
        body: ''
      });

      return 0;
    });
    for (let i = 1; i <= WINDOW / 2; i++) expect((await stream.next()).value).toBe(i);
    await expect(stream.next()).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await settle();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should retry request cancellation after overload', async () => {
    const { driver, user } = await createConnectedClient();
    const controller = new AbortController();
    const sum = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await settle();
    driver.take();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    controller.abort();
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = 0;
    user.send(new client.Log({ text: 'log' }));
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Cancel, id: 0 }, logFrame('log')]);
  });

  it.each([false, true])('should defer response construction with cancellation %s', async (cancelled) => {
    const { driver, calculator } = await createConnectedProvider();
    const build = vi.fn(() => 3n);
    const recordStart = vi.fn();

    class DeferredAdder extends provider.CalculatorRouter {
      override handleAdd(_message: provider.Add, _next: NextHandler<bigint>, context: RouteContext) {
        recordStart();
        driver.queuedBytes = MAX_BUFFERED_BYTES;

        return context.respondWith(build);
      }
    }
    calculator.use(new DeferredAdder());
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await vi.advanceTimersByTimeAsync(500);
    expect(recordStart).toHaveBeenCalledOnce();
    expect(build).not.toHaveBeenCalled();
    if (cancelled) driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(build).toHaveBeenCalledTimes(cancelled ? 0 : 1);
    if (cancelled) return;
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should defer synchronous handlers under backpressure', async () => {
    const { driver, calculator } = await createConnectedProvider();

    const adder = new Adder();
    const calls = vi.spyOn(adder, 'handleAdd');

    calculator.use(adder);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await advanceToRetry();

    const framesDuringOverload = takeFrames(driver);

    expect(calls).not.toHaveBeenCalled();

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toEqual([addResponse()]);
    expect(calls).toHaveBeenCalledTimes(1);
  });

  it('should limit deferred rejections', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 2 } });

    calculator.use(new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    for (const id of [0, 1, 2, 3]) {
      driver.deliver(Role.Provider, CONNECTION, addFrame(id, 1n, 2n));
      await settle();
    }

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.Failure, id: 2, code: ErrorCode.Overload },
      { kind: FrameKind.Failure, id: 3, code: ErrorCode.Overload },
      addResponse(),
      { ...addResponse(), id: 1 }
    ]);
  });

  it('should close the channel on rejection overflow', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 2 } });

    calculator.use(new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    for (const id of [0, 1, 2, 3, 4]) driver.deliver(Role.Provider, CONNECTION, addFrame(id, 1n, 2n));
    expect(calculator.closeReason).toBe(ErrorCode.Overload);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Close, reason: ErrorCode.Overload }]);
  });

  it.each([false, true])('should close when a rejection exceeds the frame limit (stall: %s)', async (stalled) => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, maxMessage: 1 });

    if (stalled) driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await settle();
    if (stalled) {
      driver.queuedBytes = 0;
      await advanceToRetry();
    }

    expect(calculator.closeReason).toBe(ErrorCode.Overload);
    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Close, reason: ErrorCode.Overload }]);
  });

  it('should reject requests with a zero ready item limit', async () => {
    const { driver } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 0 } });

    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Overload }]);
  });

  it('should defer credit only for active streams', async () => {
    const endedIds = [1, 2, 3, 4, 5];
    const { driver, calculator } = await createConnectedProvider({
      ...STREAM_OPTIONS,
      limits: { readyItems: endedIds.length }
    });

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    for (const id of endedIds) {
      driver.deliver(Role.Provider, CONNECTION, createSumFrame(id));
      await settle();
      driver.deliver(Role.Provider, CONNECTION, createTermFrame(id, 1n), createEndFrame(id));
      await settle();
      await settle();
    }

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.MessageCredit, id: 0, count: WINDOW - 1 },
      ...endedIds.map((id) => ({ kind: FrameKind.ResponseEnd, id }))
    ]);
  });

  it.each([
    [999, ErrorCode.Cancellation],
    [1000, ErrorCode.Timeout]
  ] as const)('should reject once on cancellation after %i ms under overload', async (elapsed, code) => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);
    const summer = new DeferredSummer();

    calculator.use(summer);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await vi.advanceTimersByTimeAsync(elapsed);
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    summer.resolveSum!(3n);
    await vi.advanceTimersByTimeAsync(CAPACITY_RETRY_MS);
    expect(takeFrames(driver)).toEqual([]);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code }]);
  });

  it('should skip a handler if the initial credit check cancels the request', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);
    const summer = new DeferredSummer();

    calculator.use(summer);
    vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });

      return 0;
    });
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }]);
    expect(summer.resolveSum).toBeUndefined();
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    expect(summer.resolveSum).toBeDefined();
    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.MessageCredit, id: 0, count: WINDOW - 1 }]);
  });

  it('should discard credit on sender cancellation', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }]);
  });

  it('should discard unread stream credit on completion', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new DeferredSummer());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.deliver(Role.Provider, CONNECTION, createEndFrame(0));
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should discard credit before rejection', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.queuedBytes = 0;
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }]);
  });

  it('should discard credit before responding', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);
    const summer = new DeferredSummer();

    calculator.use(summer);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.queuedBytes = 0;
    summer.resolveSum!(3n);
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.ResponseEnd, id: 0 }]);
  });

  it('should discard credit on response cancellation', async () => {
    const { driver, user } = await createConnectedClient(STREAM_OPTIONS);

    driver.queuedBytes = MAX_BUFFERED_BYTES - 1;

    const stream = user.send(new client.Count({ to: WINDOW }));

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    await settle();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Message, typeId: client.Count.id }]);
    driver.deliver(
      Role.Client,
      CONNECTION,
      ...Array.from({ length: WINDOW / 2 }, (_, index) => createItemFrame(index + 1))
    );

    let count = 0;

    for await (const _ of stream) if (++count === WINDOW / 2) break;
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Cancel, id: 0 }]);
  });

  it('should skip credit for completed inputs', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new DeferredSummer());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0), createTermFrame(0, 1n), createEndFrame(0));
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should skip credit for reads after stream completion', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, streamWindow: 2 });

    calculator.use(new Counter());
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.take();
    driver.deliver(Role.Provider, CONNECTION, createTermFrame(0, 1n), createTermFrame(0, 2n), createEndFrame(0));
    await vi.runAllTimersAsync();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.ResponseEnd, id: 0 }]);
  });

  it('should drop ping and complete close under overload', async () => {
    const { driver, user } = await createConnectedClient(HEALTH_CHECK);
    const closeReasons: ErrorCode[] = [];

    user.subscribeClose(({ reason }) => closeReasons.push(reason));
    driver.queuedBytes = MAX_BUFFERED_BYTES;

    expect(() => user.runHealthCheck()).not.toThrow();
    expect(() => user.close()).not.toThrow();
    expect(closeReasons).toEqual([ErrorCode.ClosedChannel]);
    expect(driver.take()).toEqual([]);
  });
});
