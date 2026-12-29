import { SampleState } from '@typeport/duplex-transport/observation';
import { HandshakeState } from '@typeport/duplex-transport';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { encodeHex } from '@typeport/duplex-test-support/harness/frames';
import { CONFIGURATIONS, monitoring } from '../support/monitoring.js';
import { runDeterministicWorkload } from '../support/monitoring/workload.js';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics, getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { LogLevel, LogEventKind, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Health, type ChannelOptions } from '../../src/index.js';
import type { TransportOptions } from '@typeport/duplex-transport';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  CONNECTION,
  HEALTH_CHECK,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';

describe('monitoring configurations', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should disable monitoring by default and return undefined readers', () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const user = new UserChannel(transport, NO_CHECKS);

    expect(getTransportMetrics(transport)).toBeUndefined();
    expect(takeLogReader(transport)).toBeUndefined();
    expect(getChannelMetrics(user)).toBeUndefined();
  });

  it.each([false, true])('should preserve bytes replies and callback order with security %s', async (secure) => {
    const baseline = await runDeterministicWorkload(CONFIGURATIONS[0]!, secure);
    const text = encodeHex(new TextEncoder().encode('hello'));

    expect(baseline.wireBatches.some((batch) => encodeHex(batch).includes(text))).toBe(!secure);
    expect(baseline.sum).toBe(42n);
    expect(baseline.confirmed).toBe(true);
    expect(baseline.callbacks).toEqual([
      'provider:ack',
      'client:ack',
      'ok?',
      'hello',
      'timeout:1',
      'timeout:2',
      'client:ClosedChannel',
      'provider:ClosedChannel'
    ]);

    for (const config of CONFIGURATIONS) {
      const result = await runDeterministicWorkload(config, secure);

      expect(result.wireBatches).toEqual(baseline.wireBatches);
      expect(result.sum).toBe(baseline.sum);
      expect(result.confirmed).toBe(baseline.confirmed);
      expect(result.callbacks).toEqual(baseline.callbacks);
      expect(getTransportMetrics(result.clientTransport) !== undefined).toBe(config.transport);
      expect(getChannelMetrics(result.user) !== undefined).toBe(config.channel);
      expect(getChannelMetrics(result.user)?.read().state).toBe(config.channel ? SampleState.End : undefined);
      expect(getChannelMetrics(result.calculator)?.read().state).toBe(config.channel ? SampleState.Live : undefined);

      const clientLog = takeLogReader(result.clientTransport);
      const providerLog = takeLogReader(result.providerTransport);

      expect(clientLog !== undefined).toBe(config.events);
      expect(providerLog !== undefined).toBe(config.events);
      if (!config.events) continue;
      expect(clientLog!.read().map((event) => event.kind)).toEqual([
        LogEventKind.SessionActivation,
        LogEventKind.ChannelClosure
      ]);
      expect(providerLog!.read().map((event) => event.kind)).toEqual([
        LogEventKind.SessionActivation,
        LogEventKind.SessionEnd
      ]);
    }
  });

  it('should select only one of two channels without transport metrics or a log', () => {
    const transport = startTransport(new MemoryDriver());
    const user = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });
    const calculator = new CalculatorChannel(transport, NO_CHECKS);

    expect(getTransportMetrics(transport)).toBeUndefined();
    expect(takeLogReader(transport)).toBeUndefined();
    expect(getChannelMetrics(user)?.read().handshakeState).toBe(HandshakeState.InFlight);
    expect(getChannelMetrics(calculator)).toBeUndefined();
    user.close();
    calculator.close();
  });

  it.each(CONFIGURATIONS)(
    'should preserve pressure and teardown with transport $transport channel $channel events $events',
    async (config) => {
      const driver = new MemoryDriver();
      const { transportOptions, channelOptions } = monitoring(config);
      const transport = startTransport(driver, transportOptions);
      const user = new UserChannel(transport, channelOptions);
      const gauges = getTransportMetrics(transport);
      const channel = getChannelMetrics(user);
      const events = takeLogReader(transport);

      await settle();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      await settle();
      driver.take();
      driver.queuedBytes = MAX_BUFFERED_BYTES;

      const probe = vi.spyOn(driver, 'getQueuedBytes');

      expect(() => user.send(new Log({ text: 'overload' }))).toThrow(
        expect.objectContaining({ code: ErrorCode.Overload })
      );

      const reads = probe.mock.calls.length;

      expect(reads).toBeGreaterThan(0);
      expect(gauges?.read().driverBytesLastObserved).toBe(config.transport ? MAX_BUFFERED_BYTES : undefined);
      expect(channel?.read().overloadReturns).toBe(config.channel ? 1 : undefined);
      expect(channel?.readDetailed().awaitingCredit).toBe(config.channel ? 0 : undefined);
      expect(probe).toHaveBeenCalledTimes(reads);
      driver.queuedBytes = 0;
      driver.resumeWrites();
      await settle();
      expect(driver.take()).toEqual([]);
      driver.disconnect();
      expect(user.closeReason).toBe(ErrorCode.ConnectionLoss);
      expect(gauges?.read().state).toBe(config.transport ? SampleState.End : undefined);
      expect(channel?.read().state).toBe(config.channel ? SampleState.End : undefined);
      expect(events?.isEnded).toBe(config.events ? true : undefined);
    }
  );

  it.each(CONFIGURATIONS)(
    'should publish health before reentrant hooks with transport $transport channel $channel events $events',
    async (config) => {
      const { transportOptions, channelOptions } = monitoring(config);
      const driver = new MemoryDriver();
      const transport = startTransport(driver, transportOptions);
      const user = new UserChannel(transport, { ...channelOptions, ...HEALTH_CHECK });
      const metrics = getChannelMetrics(user);
      const log = takeLogReader(transport);
      const transitions: unknown[] = [];

      user.subscribeHealth((health) => {
        transitions.push([
          health,
          metrics?.read().health,
          log?.read().map((event) => [event.kind, event.sessionSequence])
        ]);
        if (health === Health.Unhealthy) driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Pong });
        else user.close();
      });
      await settle();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      vi.advanceTimersByTime(400);
      expect(transitions).toEqual([
        [
          Health.Unhealthy,
          config.channel ? Health.Unhealthy : undefined,
          config.events
            ? [
                [LogEventKind.SessionActivation, 1],
                [LogEventKind.HealthDegradation, 1]
              ]
            : undefined
        ],
        [
          Health.Healthy,
          config.channel ? Health.Healthy : undefined,
          config.events ? [[LogEventKind.HealthRecovery, 1]] : undefined
        ]
      ]);
      expect(log?.read().map((event) => event.kind)).toEqual(config.events ? [LogEventKind.ChannelClosure] : undefined);
      expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
    }
  );

  it('should reject forged and wrong scope factories before they can reenter', () => {
    const driver = new MemoryDriver();
    const reenter = vi.fn(() => startTransport(driver));
    const forged = new Proxy(collectTransportMetrics, { get: reenter });

    expect(() => startTransport(driver, { metrics: forged })).toThrow(TypeError);
    expect(() => startTransport(driver, { logger: collectChannelMetrics } as unknown as TransportOptions)).toThrow(
      TypeError
    );

    const transport = startTransport(driver);

    expect(() => new UserChannel(transport, { metrics: collectTransportMetrics } as unknown as ChannelOptions)).toThrow(
      TypeError
    );
    expect(reenter).not.toHaveBeenCalled();
    expect(driver.isOpen).toBe(false);
    new UserChannel(transport, NO_CHECKS).close();
  });

  it('should validate logger capacity and level at construction', () => {
    const driver = new MemoryDriver();

    expect(() => startTransport(driver, { logger: createEventLog({ capacity: 0 }) })).toThrow(RangeError);
    expect(() => startTransport(driver, { logger: createEventLog({ capacity: 1025 }) })).toThrow(RangeError);
    expect(() => startTransport(driver, { logger: createEventLog({ capacity: 1.5 }) })).toThrow(RangeError);
    expect(() => startTransport(driver, { logger: createEventLog({ capacity: Number.NaN }) })).toThrow(RangeError);
    expect(() =>
      startTransport(driver, { logger: createEventLog({ level: 'debug' as unknown as LogLevel.Warning }) })
    ).toThrow(RangeError);

    const minTransport = startTransport(new MemoryDriver(), { logger: createEventLog({ capacity: 1 }) });
    const maxTransport = startTransport(new MemoryDriver(), { logger: createEventLog({ capacity: 1024 }) });
    const defaultTransport = startTransport(new MemoryDriver(), { logger: createEventLog() });

    expect(takeLogReader(minTransport)?.capacity).toBe(1);
    expect(takeLogReader(maxTransport)?.capacity).toBe(1024);

    const defaultReader = takeLogReader(defaultTransport)!;

    expect(defaultReader.level).toBe(LogLevel.Warning);
    expect(defaultReader.capacity).toBe(64);
    expect(takeLogReader(defaultTransport)).toBeUndefined();
  });
});
