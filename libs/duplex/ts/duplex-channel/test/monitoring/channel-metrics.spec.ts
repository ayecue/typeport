import { startTransport } from '../support/transport.js';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics, getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ChannelErrorKind } from '@typeport/duplex-transport';
import { Snapshots } from '@typeport/duplex-strategy-snapshot';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryPayloadCodec, Health, type PayloadCodec } from '../../src/index.js';
import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { Collector } from '../../../test/support/collector.mjs';
import { TurnScheduler } from '../../../duplex-transport/test/support/scheduler.js';
import { Add, Calculation, Log, Sum, UserChannel, UserRouter } from '../calculator.client.generated.js';
import { CalculatorChannel, CalculatorRouter, Confirm } from '../calculator.provider.generated.js';
import { Credentials, MemberChannel } from '../login.client.generated.js';
import { ServiceChannel, Session } from '../login.provider.generated.js';
import { Status, TrackerChannel } from '../tracking.provider.generated.js';
import {
  ack,
  Adder,
  CONNECTION,
  createBatch,
  Delayer,
  HEALTH_CHECK,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { encode, encodeBody } from '../support/frames.js';
import { deliverAll } from '../support/monitoring.js';
import { createSchedule } from '../support/scheduling.js';
import { deliverTracking } from '../support/tracking.js';
import { CapacityDriver } from '../support/transport/drivers.js';
import { attachWaitingEndpoint } from '../support/transport/output.js';

describe('channel metrics', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should_report_close_during_a_sibling_capacity_check_without_recording_overload', async () => {
    const driver = new CapacityDriver();
    const transport = startTransport(driver);
    const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });

    await settle();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    driver.take();
    attachWaitingEndpoint(transport);
    driver.onProbe = () => user.close();
    expect(() => user.send(new Log({ text: 'discard' }))).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.ChannelEnd, code: ErrorCode.ClosedChannel })
    );
    expect(getChannelMetrics(user)!.read().overloadReturns).toBe(0);
    driver.disconnect();
  });

  it.each([ErrorCode.Panic, ErrorCode.ClosedChannel])(
    'should_preserve_close_reason_%s_during_a_capacity_check_without_recording_overload',
    async (code) => {
      for (const streamItem of [false, true]) {
        const driver = new CapacityDriver();
        const transport = startTransport(driver);
        const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });
        const metrics = getChannelMetrics(user)!;

        await settle();
        driver.deliver(Role.Client, NO_CONNECTION, ack());
        await settle();

        const request = streamItem ? user.send(new Sum()) : undefined;
        const failure = { kind: ChannelErrorKind.ChannelEnd, code };

        await settle();
        driver.take();
        driver.onProbe = () => {
          if (code === ErrorCode.ClosedChannel) user.close();
          else driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Close, reason: code });
        };

        if (request) {
          const response = expect(request.response).rejects.toMatchObject(failure);

          await expect(request.stream.send(1n)).rejects.toMatchObject(failure);
          await response;
        } else {
          expect(() => user.send(new Log({ text: 'discard' }))).toThrow(expect.objectContaining(failure));
        }

        expect(user.closeReason).toBe(code);
        expect(metrics.read().overloadReturns).toBe(0);
        expect(driver.take().flatMap((batch) => batch.frames.map((frame) => frame.kind))).toEqual(
          code === ErrorCode.ClosedChannel ? [FrameKind.Close] : []
        );
        driver.disconnect();
      }
    }
  );

  it('should_count_bytes_once_per_transport_with_two_roles_reverse_requests_and_reused_ids', async () => {
    const link = new MemoryLink();
    const transportA = startTransport(link.client, { metrics: collectTransportMetrics, scheduler: link.scheduler });
    const transportB = startTransport(link.provider, { metrics: collectTransportMetrics, scheduler: link.scheduler });
    const metricsA = getTransportMetrics(transportA)!;

    let respondConfirm!: (value: boolean) => void;
    const userA = new UserChannel(transportA, { ...NO_CHECKS, metrics: collectChannelMetrics }).use(
      new (class extends UserRouter {
        override handleConfirm(): Promise<boolean> {
          return new Promise((resolve) => {
            respondConfirm = resolve;
          });
        }
      })()
    );
    const delayerA = new Delayer();
    const calculatorA = new CalculatorChannel(transportA, { ...NO_CHECKS, metrics: collectChannelMetrics }).use(
      delayerA
    );
    const userAMetrics = getChannelMetrics(userA)!;
    const calculatorAMetrics = getChannelMetrics(calculatorA)!;
    const calculatorB = new CalculatorChannel(transportB, NO_CHECKS).use(new Adder());
    const userB = new UserChannel(transportB, NO_CHECKS);

    await deliverAll(link);
    expect(userAMetrics.read().sessionsStarted).toBe(1);
    expect(calculatorAMetrics.read().sessionsStarted).toBe(1);
    expect(metricsA.read().attachedChannels).toBe(2);

    const confirmReply = calculatorB.send(new Confirm({ question: 'ready?' }));
    const addReply = userA.send(new Add({ a: 2n, b: 3n }));
    const reverseAdd = userB.send(new Add({ a: 10n, b: 20n }));

    reverseAdd.catch(() => {});
    await deliverAll(link);
    await delayerA.awaitArrival();

    const userASnap = userAMetrics.read();

    expect(userASnap.inboundRequests).toBe(1);
    expect(userASnap.outboundRequests).toBe(0);
    expect(await addReply).toBe(5n);
    expect(calculatorAMetrics.read().inboundRequests).toBe(1);

    // Close userB and reconnect reusing the same connection ID.
    userB.close(ErrorCode.ClosedChannel);
    await deliverAll(link);
    expect(calculatorAMetrics.read().sessionsEnded).toBe(1);
    expect(calculatorAMetrics.read().openingState).toBe('listening');

    const replacementUserB = new UserChannel(transportB, NO_CHECKS);

    await deliverAll(link);
    expect(calculatorAMetrics.read().sessionsStarted).toBe(2);
    expect(calculatorAMetrics.read().sessionSequence).toBe(2);
    expect(calculatorAMetrics.read().inboundRequests).toBe(0);

    // Stale completion of the old request changes neither replacement gauges nor health.
    delayerA.delayedRequests[0]!.respond(30n);
    await deliverAll(link);
    expect(calculatorAMetrics.read().inboundRequests).toBe(0);
    expect(calculatorAMetrics.read().health).toBe(Health.Healthy);
    expect(replacementUserB.connection).toBeDefined();

    respondConfirm(true);
    await deliverAll(link);
    expect(await confirmReply).toBe(true);
    expect(metricsA.read().bytesReceived).toBeGreaterThan(0);
  });

  it('should_track_opening_states_and_synchronous_close_on_session_install', async () => {
    const link = new MemoryLink();
    const clientTransport = startTransport(link.client, {
      metrics: collectTransportMetrics,
      scheduler: link.scheduler
    });
    const providerTransport = startTransport(link.provider, {
      metrics: collectTransportMetrics,
      scheduler: link.scheduler
    });
    let resolveAuth!: (session: Session) => void;
    const service = new ServiceChannel(providerTransport, {
      ...NO_CHECKS,
      metrics: collectChannelMetrics,
      openHandlers: [
        {
          routeOpen(): Promise<Session> {
            return new Promise((resolve) => {
              resolveAuth = resolve;
            });
          }
        }
      ]
    });
    const metrics = getChannelMetrics(service)!;

    await deliverAll(link);
    expect(metrics.read().openingState).toBe('listening');

    new MemberChannel(clientTransport, { ...NO_CHECKS, open: new Credentials({ user: 'ada', token: 't0k' }) });
    await deliverAll(link);
    expect(metrics.read().openingState).toBe('pendingDecision');

    vi.spyOn(link.provider, 'getQueuedBytes').mockReturnValue(MAX_BUFFERED_BYTES);
    resolveAuth(new Session({ greeting: 'hello' }));
    await deliverAll(link);
    expect(metrics.read().openingState).toBe('preparedControl');
    expect(metrics.read().sessionsStarted).toBe(0);
    expect(getTransportMetrics(providerTransport)!.read().waitingForCapacity).toBe(true);

    service.subscribeAck(() => service.close(ErrorCode.ClosedChannel));
    vi.spyOn(link.provider, 'getQueuedBytes').mockReturnValue(0);
    link.provider.receiver?.resumeWrites?.();
    await deliverAll(link);

    const final = metrics.read();

    expect(final.state).toBe('ended');
    expect(final.sessionsStarted).toBe(1);
    expect(final.sessionsEnded).toBe(1);
    expect(final.sessionSequence).toBe(1);
    expect(final.openingState).toBe('active');
    expect(final.closeReason).toBe(ErrorCode.ClosedChannel);
  });

  it('should_distinguish_overload_returns_overload_closes_policy_replacement_and_remote_rejections', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const user = new UserChannel(transport, {
      ...NO_CHECKS,
      metrics: collectChannelMetrics,
      limits: { queuedItems: 1, pendingItems: 1, readyItems: 1, activeResponses: 1 }
    });
    const metrics = getChannelMetrics(user)!;

    // Preconnection queue limit = 1: first queues, second returns local Overload.
    user.send(new Log({ text: 'first' }));
    expect(metrics.read().preconnectionMessages).toBe(1);
    expect(() => user.send(new Log({ text: 'second' }))).toThrow();
    expect(metrics.read().overloadReturns).toBe(1);

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    expect(metrics.read().preconnectionMessages).toBe(0);

    // Request exceeding pendingItems returns Overload once.
    const firstReq = user.send(new Add({ a: 1n, b: 1n }));
    const secondReq = user.send(new Add({ a: 2n, b: 2n }));

    await expect(secondReq).rejects.toMatchObject({ code: ErrorCode.Overload });
    expect(metrics.read().overloadReturns).toBe(2);

    // Remote rejection with ErrorCode.Overload must NOT count as local overloadReturns.
    driver.deliver(Role.Client, CONNECTION, {
      kind: FrameKind.Failure,
      id: 0,
      code: ErrorCode.Overload,
      body: ''
    });
    await expect(firstReq).rejects.toMatchObject({ code: ErrorCode.Overload });
    expect(metrics.read().overloadReturns).toBe(2);

    // Policy replacement on snapshot delivery must NOT count as overloadReturns.
    const { tracker, transport: snapTransport } = await createSchedule();

    expect(getTransportMetrics(snapTransport)).toBeUndefined();

    const limits = { keys: 3, bytes: 160, updateBytes: 80 };
    const monitoredDriver = new MemoryDriver();
    const monitoredTransport = startTransport(monitoredDriver);
    const snapshots = new Snapshots(limits);

    monitoredTransport.registerStrategy(snapshots);

    const monitoredTracker = new TrackerChannel(monitoredTransport, { ...NO_CHECKS, metrics: collectChannelMetrics });
    const trackerMetrics = getChannelMetrics(monitoredTracker)!;

    deliverTracking(monitoredDriver, Role.Client, NO_CONNECTION, open());
    await settle();
    monitoredTracker.bindDelivery(Status, Snapshots, { limits, maxAge: 100 });
    expect(monitoredTracker.offerDelivery(new Status({ entityId: 1, text: 'a' }))).toBe('stored');
    expect(monitoredTracker.offerDelivery(new Status({ entityId: 1, text: 'b' }))).toBe('replaced');
    expect(trackerMetrics.read().overloadReturns).toBe(0);
    expect(tracker.connection).toBeDefined();

    // Remote Close(Overload) on client must NOT count as local overloadCloses.
    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.Overload });
    await settle();
    expect(metrics.read().overloadCloses).toBe(0);

    // Local overload closure counts overloadCloses once.
    const overloadedDriver = new MemoryDriver();
    const overloadedTransport = startTransport(overloadedDriver);
    const overloadedCalc = new CalculatorChannel(overloadedTransport, {
      ...NO_CHECKS,
      metrics: collectChannelMetrics,
      limits: { queuedItems: 1, pendingItems: 1, readyItems: 1, activeResponses: 1 }
    });
    const overloadedMetrics = getChannelMetrics(overloadedCalc)!;

    await settle();
    overloadedDriver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    overloadedDriver.deliver(
      Role.Provider,
      CONNECTION,
      { kind: FrameKind.Message, typeId: Log.id, id: undefined, body: encodeBody(new Log({ text: '1' })) },
      { kind: FrameKind.Message, typeId: Log.id, id: undefined, body: encodeBody(new Log({ text: '2' })) }
    );
    expect(overloadedMetrics.read().overloadCloses).toBe(1);
    expect(overloadedMetrics.read().state).toBe('ended');
  });

  it('should_count_invalid_notifications_only_on_decode_or_validation_failure', async () => {
    let routerInvoked = false;
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const calculator = new CalculatorChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics }).use(
      new (class extends CalculatorRouter {
        override handleLog(): void {
          routerInvoked = true;
          throw new Error('user handler error');
        }
      })()
    );
    const metrics = getChannelMetrics(calculator)!;

    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    // Unknown type ID -> excluded.
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Message,
      typeId: 999,
      id: undefined,
      body: '010203'
    });
    await settle();
    expect(metrics.read().invalidNotifications).toBe(0);

    // Corrupted body for known Log notification -> counted once.
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Message,
      typeId: Log.id,
      id: undefined,
      body: '80'
    });
    await settle();
    expect(metrics.read().invalidNotifications).toBe(1);

    // Valid notification whose user router throws -> excluded.
    driver.dispatch(
      encode(
        createBatch(Role.Client, CONNECTION, {
          kind: FrameKind.Message,
          typeId: Log.id,
          id: undefined,
          body: encodeBody(new Log({ text: 'boom' }))
        })
      )
    );
    expect(routerInvoked).toBe(true);
    expect(metrics.read().invalidNotifications).toBe(1);
  });

  it('should_compute_waiting_for_credit_only_on_detailed_read_and_allow_reentrant_reads', async () => {
    let readDuringQueuedBytes = false;
    let readDuringCodec = false;
    let readDuringStrategy = false;

    const driver = new (class extends MemoryDriver {
      onQueuedBytes?: () => void;

      override getQueuedBytes(): number {
        this.onQueuedBytes?.();

        return super.getQueuedBytes();
      }
    })();

    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const transportMetrics = getTransportMetrics(transport)!;

    let reentrantGuard = false;

    driver.onQueuedBytes = () => {
      if (reentrantGuard) return;
      reentrantGuard = true;
      try {
        expect(transportMetrics.read().state).toBe('live');
        readDuringQueuedBytes = true;
      } finally {
        reentrantGuard = false;
      }
    };

    const baseCodec = BinaryPayloadCodec.INSTANCE;
    const codec: PayloadCodec = {
      encodeMessage(message, writer) {
        if (!readDuringCodec) {
          expect(transportMetrics.read().state).toBe('live');
          readDuringCodec = true;
        }

        baseCodec.encodeMessage(message, writer);
      },
      decodeMessage: (type, reader) => baseCodec.decodeMessage(type, reader),
      encodeSegment: (segment, type, value, writer) => baseCodec.encodeSegment(segment, type, value, writer),
      decodeSegment: (segment, type, reader) => baseCodec.decodeSegment(segment, type, reader),
      encodeHandshake: (kind, handshake, value, writer) => baseCodec.encodeHandshake(kind, handshake, value, writer),
      decodeHandshake: (kind, handshake, reader) => baseCodec.decodeHandshake(kind, handshake, reader)
    };

    const limits = { keys: 3, bytes: 160, updateBytes: 80 };
    const snapshots = new Snapshots(limits);
    const originalOffer = snapshots.offer.bind(snapshots);

    snapshots.offer = (...args) => {
      expect(transportMetrics.read().state).toBe('live');
      readDuringStrategy = true;

      return originalOffer(...args);
    };

    transport.registerStrategy(snapshots);

    const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics, codec });
    const userMetrics = getChannelMetrics(user)!;

    await settle();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    // Open a streaming request (Sum) and exhaust initial credit (1) so writer waits for credit.
    const { stream, response } = user.send(new Sum());

    response.catch(() => {});
    await stream.send(1n);

    const blockedWrite = stream.send(2n);

    blockedWrite.catch(() => {});

    // Constant-time read() omits waitingForCredit; readDetailed() computes it.
    const fast = userMetrics.read();
    const detailed = userMetrics.readDetailed();

    expect(fast.outboundRequests).toBe(1);
    expect(fast.waitingForCredit).toBeUndefined();
    expect(detailed.waitingForCredit).toBe(1);

    // Strategy reentrant read check on another channel of same transport.
    const tracker = new TrackerChannel(transport, NO_CHECKS);

    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    await settle();
    tracker.bindDelivery(Status, Snapshots, { limits, maxAge: 100 });
    tracker.offerDelivery(new Status({ entityId: 1, text: 'hi' }));

    expect(readDuringQueuedBytes).toBe(true);
    expect(readDuringCodec).toBe(true);
    expect(readDuringStrategy).toBe(true);

    // Closing channel preserves waitingForCredit in final Ended snapshot.
    user.close(ErrorCode.ClosedChannel);
    expect(userMetrics.read().state).toBe('ended');
    expect(userMetrics.read().waitingForCredit).toBe(1);
  });

  it('should_preserve_session_and_overload_counts_after_collecting_a_live_channel', async () => {
    vi.useRealTimers();

    const collector = new Collector();
    const createReader = () => {
      const driver = new MemoryDriver();
      const scheduler = new TurnScheduler();
      const transport = startTransport(driver, { scheduler });
      const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });

      scheduler.drainDeferred();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      scheduler.drainDeferred();
      driver.queuedBytes = MAX_BUFFERED_BYTES;
      expect(() => user.send(new Log({ text: 'overload' }))).toThrow(
        expect.objectContaining({ code: ErrorCode.Overload })
      );

      return getChannelMetrics(user)!;
    };

    const reader = createReader();

    expect(reader.read().state).toBe('live');
    await collector.collect();
    expect(reader.read()).toMatchObject({
      state: 'detached',
      sessionsStarted: 1,
      overloadReturns: 1,
      openingState: undefined,
      closeReason: undefined
    });
  });

  it('should_record_client_opening_failure_and_preserve_pre_cleanup_gauges', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const user = new UserChannel(transport, { ...HEALTH_CHECK, metrics: collectChannelMetrics });
    const metrics = getChannelMetrics(user)!;

    user.send(new Log({ text: 'queued-before-failure' }));
    await settle();
    expect(metrics.read().openingState).toBe('opening');
    expect(metrics.read().preconnectionMessages).toBe(1);

    driver.deliver(Role.Client, NO_CONNECTION, {
      kind: FrameKind.Refuse,
      id: 0,
      reason: ErrorCode.Denial,
      core: CORE,
      protocol: Calculation.version,
      majors: [Calculation.version.major],
      payload: new Uint8Array(0)
    });
    await settle();

    const final = metrics.read();

    expect(final.state).toBe('ended');
    expect(final.closeReason).toBe(ErrorCode.Denial);
    expect(final.openingState).toBe('opening');
    expect(final.preconnectionMessages).toBe(1);
  });
});
