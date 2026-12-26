import { startTransport } from '../support/transport.js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { Health } from '../../src/session/health.js';
import { NO_CONNECTION } from '@typeport/duplex-transport/endpoint';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Requirement, Role, Violation } from '@typeport/duplex-core';
import type { NextHandler, ResponseWriter, RouteContext } from '../../src/index.js';
import * as client from '../calculator.client.generated.js';
import { DivisionFailure, Phase, Quotient } from '../calculator.provider.generated.js';
import * as provider from '../calculator.provider.generated.js';
import {
  ack,
  createBatch,
  Confirmer,
  createConnectedClient,
  createConnectedProvider,
  createMemoryTransport,
  CONNECTION,
  Delayer,
  Divider,
  Failer,
  HEALTH_CHECK,
  logFrame,
  MemoryDriver,
  MemoryLink,
  waitForLog,
  waitForProgress,
  NO_CHECKS,
  createPair,
  pongEach,
  createProgress,
  restoreMocksAndTimers,
  createRoutedPair,
  settle,
  createWatchedClient,
  InvalidAdder,
  zeroRandomValues
} from '../support/channel.js';
import { encodeBody } from '../support/frames.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('the batches', () => {
  it('should_batch_writes_at_the_end_of_each_task', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'a' }));
    user.send(new client.Log({ text: 'b' }));

    const before = driver.take();

    await settle();
    expect(before).toEqual([]);
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('a'), logFrame('b'))]);
  });

  it('should_post_full_batches_immediately', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'x'.repeat(70_000) }));
    expect(driver.take()).toHaveLength(1);
  });

  it('should_split_large_messages_into_bounded_batches', async () => {
    const link = new MemoryLink();
    const calculator = new provider.CalculatorChannel(link.providerTransport, NO_CHECKS);
    const user = new client.UserChannel(link.clientTransport, NO_CHECKS);

    link.deliver();

    const loggedMessage = waitForLog(calculator);
    const text = 'x'.repeat(1 << 20);

    user.send(new client.Log({ text }));
    link.deliver();
    expect((await loggedMessage).text).toBe(text);

    const large = link.deliveredBatches.filter((batch) => batch.length > 1024);

    expect(large.length).toBeGreaterThanOrEqual(16);
    expect(link.deliveredBatches.every((batch) => batch.length <= 64 * 1024 + 16)).toBe(true);
  });

  it('should_reject_oversized_messages_without_sending', async () => {
    const { driver, user } = await createConnectedClient({ ...NO_CHECKS, maxMessage: 1024 });
    const sendLog = () => user.send(new client.Log({ text: 'x'.repeat(2048) }));

    expect(sendLog).toThrow(ChannelError.reject(ErrorCode.Overload));
    await settle();
    expect(driver.take()).toEqual([]);
  });

  it('should_reject_messages_when_the_driver_exhausts_transport_capacity', async () => {
    const { driver, user } = await createConnectedClient(NO_CHECKS);

    driver.queuedBytes = 16 * 1024 * 1024;

    const sendLog = () => user.send(new client.Log({ text: 'x' }));

    expect(sendLog).toThrow(ChannelError.reject(ErrorCode.Overload));
    await settle();
    expect(driver.take()).toEqual([]);
  });

  it('should_reject_timed_out_requests_and_abort_the_handler', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const link = new MemoryLink();
    const calculator = new provider.CalculatorChannel(link.providerTransport, NO_CHECKS);
    let signal: AbortSignal | undefined;

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleCount(
          _message: provider.Count,
          _stream: ResponseWriter<Phase, number>,
          _next: NextHandler<bigint>,
          context: RouteContext
        ): Promise<bigint> {
          signal = context.signal;

          return new Promise(() => undefined);
        }
      })()
    );

    const user = new client.UserChannel(link.clientTransport, NO_CHECKS);

    link.deliver();

    const stream = user.send(new client.Count({ to: 3 }));

    link.deliver();
    await Promise.resolve();
    link.deliver();
    vi.advanceTimersByTime(1000);
    link.deliver();
    await expect(stream.start()).rejects.toEqual(ChannelError.reject(ErrorCode.Timeout));
    expect(signal?.aborted).toBe(true);
  });

  it('should_flush_ping_and_close_immediately_on_close', async () => {
    const { driver, user } = await createConnectedClient(HEALTH_CHECK);

    user.runHealthCheck();
    user.close();
    expect(driver.take()).toEqual([
      createBatch(
        Role.Client,
        CONNECTION,
        { kind: FrameKind.Ping },
        { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel }
      )
    ]);
  });
});

describe('Channel', () => {
  it('should_respond_to_client_requests', async () => {
    const { user, calculator } = createPair();

    calculator.use(new Divider());

    const quotient = await user.send(new client.Divide({ dividend: 7n, divisor: 3n }));

    expect(quotient).toEqual(new client.Quotient.WithRemainder({ value: 2n, remainder: 1n }));
  });

  it('should_respond_to_provider_requests', async () => {
    const { user, calculator } = createPair();

    user.use(new Confirmer());

    const confirmation = calculator.send(new provider.Confirm({ question: 'continue?' }));

    await expect(confirmation).resolves.toBe(true);
  });

  it('should_route_notifications_as_message_instances', async () => {
    const { user, calculator } = createPair();
    const loggedMessage = waitForLog(calculator);

    user.send(new client.Log({ text: 'hello' }));

    const message = await loggedMessage;

    expect(message).toBeInstanceOf(provider.Log);
    expect(message.text).toBe('hello');
  });

  it('should_instantiate_nested_message_types', async () => {
    const { user, calculator } = createPair();
    const progressMessage = waitForProgress(user);

    calculator.send(createProgress('almost'));

    const message = await progressMessage;

    expect(message.phase).toBe(client.Phase.Active);
    expect(message.steps[0]).toBeInstanceOf(client.Step);
    expect(message.steps[0]!.result).toEqual(new client.Quotient.WithRemainder({ value: 2n, remainder: 1n }));
    expect(message.steps[1]!.result).toBeNull();
    expect(message.counts).toEqual({ divisions: 1 });
    expect(message.note).toBe('almost');
  });

  it('should_run_routers_in_order_and_return_the_next_reply', async () => {
    const { user } = createRoutedPair();
    const addition = user.send(new client.Add({ a: 1n, b: 2n }));

    await expect(addition).resolves.toBe(6n);
  });

  it('should_forward_unhandled_messages_to_the_next_router', async () => {
    const { user } = createRoutedPair();
    const quotient = user.send(new client.Divide({ dividend: 6n, divisor: 3n }));

    await expect(quotient).resolves.toEqual(new client.Quotient.Exact({ value: 2n }));
  });

  it('should_stop_at_the_first_router_handling_a_notification', async () => {
    const { user, logger } = createRoutedPair();
    const loggedMessage = logger.waitForNext();

    user.send(new client.Log({ text: 'adding' }));
    await loggedMessage;
    expect(logger.loggedTexts).toEqual(['adding']);
  });

  it('should_reject_requests_when_the_router_throws', async () => {
    const { user, calculator } = createPair();

    calculator.use(new Failer());

    const addition = user.send(new client.Add({ a: 1n, b: 2n }));

    await expect(addition).rejects.toEqual(ChannelError.reject(ErrorCode.HandlerFailure));
  });

  it.each([false, true])('should_return_the_handler_violation_to_the_caller (async: %s)', async (deferred) => {
    const { user, calculator } = createPair();
    const violation = new Violation({ path: [0, 2], requirement: Requirement.Limit });

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd(): Promise<never> {
          const error = ChannelError.createInvalid(violation);

          if (deferred) return Promise.reject(error);
          throw error;
        }
      })()
    );

    await expect(user.send(new client.Add({ a: 1n, b: 2n }))).rejects.toMatchObject({
      code: ErrorCode.Invalid,
      violation: { path: [0, 2], requirement: Requirement.Limit }
    });
  });

  it('should_settle_requests_after_an_unencodable_handler_rejection', async () => {
    const { user, calculator } = createPair();
    const violation = new Violation({ path: [0], requirement: Requirement.Limit });

    Object.defineProperty(violation.path, 0, {
      get() {
        throw new TypeError('cannot encode the path');
      }
    });

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd(message: provider.Add): bigint {
          if (message.a === 0n) throw ChannelError.reject(ErrorCode.Invalid);
          if (message.a === 1n)
            throw ChannelError.createInvalid(new Violation({ path: [-1], requirement: Requirement.Limit }));
          if (message.a === 2n) throw ChannelError.createInvalid(violation);

          return message.a + message.b;
        }
      })()
    );

    const results = await Promise.allSettled([0n, 1n, 2n, 3n].map((a) => user.send(new client.Add({ a, b: 5n }))));

    expect(results).toMatchObject([
      { status: 'rejected', reason: { code: ErrorCode.HandlerFailure } },
      { status: 'rejected', reason: { code: ErrorCode.HandlerFailure } },
      { status: 'rejected', reason: { code: ErrorCode.HandlerFailure } },
      { status: 'fulfilled', value: 8n }
    ]);
  });

  it('should_propagate_declared_router_failures', async () => {
    const { user, calculator } = createPair();

    calculator.use(new Failer());

    const quotient = user.send(new client.Divide({ dividend: 1n, divisor: 0n }));

    await expect(quotient).rejects.toEqual(ChannelError.fail(client.DivisionFailure.ByZero));
  });

  it('should_reject_unhandled_requests', async () => {
    const { user } = createPair();
    const addition = user.send(new client.Add({ a: 1n, b: 2n }));

    await expect(addition).rejects.toEqual(ChannelError.reject(ErrorCode.UnhandledMessage));
  });

  it('should_reject_requests_when_reply_encoding_fails', async () => {
    const { user, calculator } = createPair();

    calculator.use(new InvalidAdder());

    const addition = user.send(new client.Add({ a: 1n, b: 2n }));

    await expect(addition).rejects.toEqual(ChannelError.reject(ErrorCode.MalformedMessage));
  });

  it('should_discard_requests_that_fail_to_encode', async () => {
    const { driver, user } = await createConnectedClient();
    const addition = user.send(new client.Add({ a: 2n ** 64n, b: 0n }));

    user.send(new client.Log({ text: 'after' }));
    await settle();
    await expect(addition).rejects.toThrow(RangeError);
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('after'))]);
  });

  it('should_run_the_health_check_on_a_timer_of_the_scheduler', async () => {
    const { transport, scheduler } = createMemoryTransport();
    const interval = vi.spyOn(scheduler, 'scheduleInterval');
    const user = new client.UserChannel(transport, HEALTH_CHECK);

    await settle();
    user.close();
    expect(interval).toHaveBeenCalledWith(HEALTH_CHECK.healthCheck.interval, expect.any(Function));
  });

  it('should_accept_request_bursts_within_default_limits', async () => {
    const BURST = 8192;
    const { user, calculator } = createPair();
    const releases: (() => void)[] = [];

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd(message: provider.Add): Promise<bigint> {
          return new Promise((resolve) => releases.push(() => resolve(message.a + message.b)));
        }
      })()
    );
    await vi.waitFor(() => expect(user.connection).toBeDefined());

    const sums = Array.from({ length: BURST }, (_, a) => user.send(new client.Add({ a: BigInt(a), b: 1n })));

    await vi.waitFor(() => expect(releases).toHaveLength(BURST));
    for (const release of releases) release();
    expect(await Promise.all(sums)).toEqual(Array.from({ length: BURST }, (_, a) => BigInt(a + 1)));
  });
  it('should_handle_bursts_above_the_concurrency_limit_with_fast_handlers', async () => {
    const BURST = 10_000;
    const { user, calculator } = createPair();

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleAdd(message: provider.Add): bigint {
          return message.a + message.b;
        }
      })()
    );
    await vi.waitFor(() => expect(user.connection).toBeDefined());

    const sums = Array.from({ length: BURST }, (_, a) => user.send(new client.Add({ a: BigInt(a), b: 1n })));

    expect(await Promise.all(sums)).toEqual(Array.from({ length: BURST }, (_, a) => BigInt(a + 1)));
  });
});

describe('health checks', () => {
  it('should_notify_only_active_listeners_of_health_changes', async () => {
    const { driver, user, healthReports, removedHealthReports } = await createWatchedClient();

    pongEach(driver, 10);

    vi.advanceTimersByTime(400);
    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Pong });
    expect(user.health).toBe(Health.Healthy);
    expect(healthReports).toEqual([Health.Unhealthy, Health.Healthy]);
    expect(removedHealthReports).toEqual([]);
  });
});

describe('cancelling', () => {
  it('should_abort_the_handler_on_request_cancellation', async () => {
    const { user, calculator } = createPair();
    const delayer = new Delayer();

    calculator.use(delayer);

    const controller = new AbortController();
    const sum = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await delayer.awaitArrival();

    const [delayedRequest] = delayer.delayedRequests;
    const abortEvent = new Promise((resolve) => delayedRequest!.signal.addEventListener('abort', resolve));

    controller.abort();
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await abortEvent;
    expect(delayedRequest!.signal.aborted).toBe(true);
  });

  it('should_suppress_replies_after_sender_cancellation', async () => {
    const { driver, calculator } = await createConnectedProvider();
    let sendResult: Promise<void> | undefined;

    calculator.use(
      new (class extends provider.CalculatorRouter {
        override handleCount(
          _message: provider.Count,
          stream: ResponseWriter<Phase, number>,
          _next: NextHandler<bigint>,
          context: RouteContext
        ): Promise<bigint> {
          stream.start(Phase.Active);
          context.signal.addEventListener('abort', () => {
            sendResult = stream.send(1);
            sendResult.catch(() => undefined);
          });

          return new Promise(() => undefined);
        }
      })()
    );
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Message,
      typeId: client.Count.id,
      id: 0,
      body: encodeBody(new client.Count({ to: 3 }))
    });
    await settle();
    driver.take();
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();
    await expect(sendResult).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));

    const kinds = driver.take().flatMap(({ frames }) => frames.map((frame) => frame.kind));

    expect(kinds).toEqual([FrameKind.Failure]);
  });

  it('should_skip_requests_aborted_before_send', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);
    const controller = new AbortController();
    const sum = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    controller.abort();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));

    const kinds = driver.take().flatMap(({ frames }) => frames.map((frame) => frame.kind));

    expect(kinds).not.toContain(FrameKind.Message);
  });
});

describe('queued messages', () => {
  it('should_preserve_message_values_queued_before_connection', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);
    const fields = { text: 'as sent' };

    user.send(new client.Log(fields));
    fields.text = 'changed';
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    const messages = driver.take().flatMap(({ frames }) => frames.filter((frame) => frame.kind === FrameKind.Message));

    expect(messages).toEqual([logFrame('as sent')]);
  });
});
