import { startTransport } from '../support/transport.js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { NO_CONNECTION } from '@typeport/duplex-transport/endpoint';
import type { NextHandler, RouteContext } from '../../src/index.js';
import * as client from '../calculator.client.generated.js';
import * as provider from '../calculator.provider.generated.js';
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
} from '../support/channel.js';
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
import { encodeFrame, encodeHex } from '../support/frames.js';
import { addResponse } from '../support/order.js';
import { Counter, STREAM_OPTIONS, WINDOW } from '../support/streams.js';

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

describe('a channel over an overloaded transport', () => {
  it('should_complete_drain_on_request_withdrawal', async () => {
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

  it('should_resume_notifications_after_request_cancellation', async () => {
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

  it('should_send_open_once_when_capacity_changes', async () => {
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

  it('should_send_the_final_close_when_capacity_changes', async () => {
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

  it('should_ignore_a_repeat_during_the_refusal_capacity_check', async () => {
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

  it('should_retry_version_refusal_once_for_repeated_open_frames', async () => {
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

  it('should_retry_only_listen_after_remote_close', async () => {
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

  it('should_cancel_the_pending_retry_when_listen_triggers_open', async () => {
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

  it('should_cancel_handshake_retries_on_local_close', async () => {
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

  it('should_include_deferred_responses_in_drain', async () => {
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

  it('should_count_cancelled_requests_until_dispatch', async () => {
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

  it('should_bound_notifications_behind_a_stalled_request', async () => {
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

  it('should_allow_concurrent_response_middleware', async () => {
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

  it('should_release_response_builders_without_retry_timers', async () => {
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

  it('should_dispatch_prior_notifications_and_cancel_unstarted_requests_before_id_reuse', async () => {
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

  it('should_isolate_duplicate_open_reassembly', async () => {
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

  it('should_ignore_oversized_duplicate_requests', async () => {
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

  it('should_ignore_oversized_frames_for_other_connections', async () => {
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
    'should_release_the_exchange_after_oversized_final_response_frame_%s',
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

  it('should_defer_connection_acceptance_under_load', async () => {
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

  it('should_preserve_notification_order_after_overload', async () => {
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

  it('should_resume_queued_requests_after_overload', async () => {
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

  it('should_skip_queued_notifications_above_the_message_limit', async () => {
    const { driver, calculator } = await createProvider({ ...NO_CHECKS, maxMessage: 1024 });

    calculator.send(createProgress('notification 0'));
    calculator.send(createProgress('x'.repeat(2048)));
    calculator.send(createProgress('notification 1'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0), createProgressFrame(1)]);
  });

  it('should_discard_queued_notifications_on_channel_close', async () => {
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

  it('should_queue_messages_until_ack', async () => {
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

  it('should_grant_initial_credit_after_overload', async () => {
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

  it('should_resume_credit_replenishment', async () => {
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

  it.each(['direct', 'deferred'])('should_skip_a_%s_cancellation_once_the_peer_responds', async (mode) => {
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

  it('should_skip_response_credit_when_the_capacity_check_ends_the_stream', async () => {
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

  it('should_retry_request_cancellation_after_overload', async () => {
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

  it.each([false, true])('should_defer_response_construction_with_cancellation_%s', async (cancelled) => {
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

  it('should_defer_synchronous_handlers_under_backpressure', async () => {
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

  it('should_limit_deferred_rejections', async () => {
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

  it('should_close_the_channel_on_rejection_overflow', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 2 } });

    calculator.use(new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    for (const id of [0, 1, 2, 3, 4]) driver.deliver(Role.Provider, CONNECTION, addFrame(id, 1n, 2n));
    expect(calculator.closeReason).toBe(ErrorCode.Overload);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Close, reason: ErrorCode.Overload }]);
  });

  it.each([false, true])('should_close_when_a_rejection_exceeds_the_frame_limit (stall: %s)', async (stalled) => {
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

  it('should_reject_requests_with_a_zero_ready_item_limit', async () => {
    const { driver } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 0 } });

    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Overload }]);
  });

  it('should_defer_credit_only_for_active_streams', async () => {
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
  ] as const)('should_reject_once_on_cancellation_after_%i_ms_under_overload', async (elapsed, code) => {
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

  it('should_skip_a_handler_if_the_initial_credit_check_cancels_the_request', async () => {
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

  it('should_discard_credit_on_sender_cancellation', async () => {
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

  it('should_discard_unread_stream_credit_on_completion', async () => {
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

  it('should_discard_credit_before_rejection', async () => {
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

  it('should_discard_credit_before_responding', async () => {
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

  it('should_discard_credit_on_response_cancellation', async () => {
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

  it('should_skip_credit_for_completed_inputs', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new DeferredSummer());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0), createTermFrame(0, 1n), createEndFrame(0));
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should_skip_credit_for_reads_after_stream_completion', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, streamWindow: 2 });

    calculator.use(new Counter());
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.take();
    driver.deliver(Role.Provider, CONNECTION, createTermFrame(0, 1n), createTermFrame(0, 2n), createEndFrame(0));
    await vi.runAllTimersAsync();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.ResponseEnd, id: 0 }]);
  });

  it('should_drop_ping_and_complete_close_under_overload', async () => {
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
