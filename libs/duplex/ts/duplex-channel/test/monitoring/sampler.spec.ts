import { RegistrationStatus } from '../../examples/monitoring/sampler/registration.js';
import { SampleState } from '@typeport/duplex-transport/observation';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics } from '@typeport/duplex-metrics-channel';
import { LogEventKind, LogLevel, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { ErrorCode, Role } from '@typeport/duplex-core';
import type { DetachedBatch } from '../../examples/monitoring/batch/index.js';
import type { ProcessedBatch } from '../../examples/monitoring/processing/result.js';
import { Sampler } from '../../examples/monitoring/sampler/index.js';
import { CooperativeExportSink } from '../../examples/monitoring/sinks/cooperative/sink.js';
import { NodeWorkerExportSink } from '../../examples/monitoring/sinks/worker/sink.js';
import { Add, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ack,
  Adder,
  HEALTH_CHECK,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle
} from '@typeport/duplex-test-support/harness/channel';

describe('detached bounded delayed sampler and Node worker export', () => {
  afterEach(restoreMocksAndTimers);

  it('should rotate bounded groups and stop shared timer when idle', async () => {
    const batches: DetachedBatch[] = [];
    const sink = new CooperativeExportSink({
      maxSlots: 1,
      emit: (_processed, batch) => batches.push(batch)
    });
    let now = 1000;
    let timerCallback: (() => void) | undefined;
    let timerStopped = 0;

    const sampler = new Sampler({
      sink,
      intervalMs: 1000,
      maxTransports: 40,
      maxChannels: 40,
      maxTransportsPerTick: 32,
      maxEventsPerTransport: 16,
      maxChannelsPerTick: 32,
      clock: () => now,
      scheduleInterval: (_period, task) => {
        timerCallback = task;

        return () => {
          timerCallback = undefined;
          timerStopped++;
        };
      }
    });

    const handles = [];

    for (let index = 0; index < 36; index++) {
      const driver = new MemoryDriver();
      const transport = startTransport(driver, {
        metrics: collectTransportMetrics,
        logger: createEventLog({ level: LogLevel.Information, capacity: 32 })
      });
      const channel = new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics });

      handles.push(sampler.registerTransport(transport));
      handles.push(sampler.registerChannel(channel));
    }

    expect(sampler.hasActiveTimer).toBe(true);
    expect(timerCallback).toBeDefined();

    // Tick 1: bounded to 32 transports and 32 channels.
    timerCallback!();
    expect(batches).toHaveLength(1);
    expect(batches[0]!.transports).toHaveLength(32);
    expect(batches[0]!.channels).toHaveLength(32);

    // Tick 2: rotates to remaining 4 + wraps around to first 28 with positive sampleAgeMs!
    now = 2500;
    timerCallback!();
    expect(batches).toHaveLength(2);
    expect(batches[1]!.transports).toHaveLength(32);
    expect(batches[1]!.transports[0]!.localId).not.toBe(batches[0]!.transports[0]!.localId);
    expect(batches[1]!.transports.at(-1)!.sampleAgeMs).toBe(1500);

    // Unregistering all stops the single shared timer automatically.
    for (const handle of handles) handle.unregister();
    expect(sampler.hasActiveTimer).toBe(false);
    expect(timerStopped).toBe(1);
  });

  it('should skip sampling at export capacity', async () => {
    const result: ProcessedBatch[] = [];
    const sink = new CooperativeExportSink({
      maxSlots: 1,
      emit: (batch) => result.push(batch)
    });
    let now = 0;
    const sampler = new Sampler({
      sink,
      intervalMs: 1000,
      clock: () => now,
      scheduleInterval: () => () => {}
    });

    const link = new MemoryLink();
    const clientTransport = startTransport(link.client, {
      scheduler: link.scheduler,
      metrics: collectTransportMetrics,
      logger: createEventLog({ level: LogLevel.Information, capacity: 4 })
    });
    const providerTransport = startTransport(link.provider, {
      metrics: collectTransportMetrics,
      scheduler: link.scheduler
    });
    const user = new UserChannel(clientTransport, HEALTH_CHECK);

    new CalculatorChannel(providerTransport, HEALTH_CHECK).use(new Adder());
    link.deliver();

    const metricsReader = getTransportMetrics(clientTransport)!;
    const logReader = takeLogReader(clientTransport)!;

    sampler.registerTransportReaders(metricsReader, logReader);

    expect(sampler.sampleNow()).toBe(true);
    expect(result).toHaveLength(1);
    expect(logReader.unreadCount).toBe(0);

    sink.pause();
    now = 1000;
    expect(sampler.sampleNow()).toBe(true);

    for (let second = 2; second <= 61; second++) {
      now = second * 1000;

      const reply = user.send(new Add({ a: BigInt(second), b: 1n }));

      link.deliver();
      expect(await reply).toBe(BigInt(second + 1));

      expect(sampler.sampleNow()).toBe(false);
    }

    expect(sampler.getStatistics().skippedTicks).toBe(60);
    expect(sampler.getStatistics().batchesSubmitted).toBe(2);

    link.client.receiver?.handleDisconnect();
    expect(logReader.unreadCount).toBeGreaterThan(0);

    const unreadBeforeRelease = logReader.unreadCount;

    expect(sampler.sampleNow()).toBe(false);
    expect(logReader.unreadCount).toBe(unreadBeforeRelease);

    sink.resume();
    expect(result).toHaveLength(2);

    now = 62_000;
    expect(sampler.sampleNow()).toBe(true);
    expect(result).toHaveLength(3);

    // Rates use counter deltas over the 61-second sample interval.
    const finalRate = result[2]!.rates[0]!;

    expect(finalRate.recordsSubmittedPerSecond).toBeGreaterThan(0);
    expect(finalRate.bytesSubmittedPerSecond).toBeGreaterThan(0);
    expect(result[2]!.logLines.length).toBeGreaterThan(0);
  });

  it('should rotate grants across owners and report full or failed registration status', () => {
    const sink = new CooperativeExportSink({ maxSlots: 1 });
    const samplerA = new Sampler({ sink, maxTransports: 1, scheduleInterval: () => () => {} });
    const samplerB = new Sampler({ sink, maxTransports: 2, scheduleInterval: () => () => {} });

    const t1 = startTransport(new MemoryDriver(), { metrics: collectTransportMetrics });
    const t2 = startTransport(new MemoryDriver(), { metrics: collectTransportMetrics });
    const t3 = startTransport(new MemoryDriver(), { metrics: collectTransportMetrics });

    expect(samplerA.registerTransport(t1).status).toBe(RegistrationStatus.Registered);
    expect(samplerA.registerTransport(t2).status).toBe(RegistrationStatus.Full);
    expect(samplerB.registerTransport(t2).status).toBe(RegistrationStatus.Registered);

    sink.pause();
    expect(samplerA.sampleNow()).toBe(true);
    expect(samplerB.sampleNow()).toBe(false);
    sink.resume();
    expect(samplerA.sampleNow()).toBe(false); // owner 2 is at head of waiting rotation
    expect(samplerB.sampleNow()).toBe(true);

    // Failed sink disables new registrations without throwing or refusing protocol connections.
    sink.failSink();
    expect(samplerB.registerTransport(t3).status).toBe(RegistrationStatus.Disabled);
  });

  it('should export detached buffers through node worker thread and compute rates', async () => {
    const received: ProcessedBatch[] = [];
    const sink = new NodeWorkerExportSink({
      maxSlots: 1,
      onAfterProcess: (result) => received.push(result)
    });

    try {
      let now = 1000;
      const sampler = new Sampler({
        sink,
        intervalMs: 1000,
        clock: () => now,
        scheduleInterval: () => () => {}
      });

      const link = new MemoryLink();
      const clientTransport = startTransport(link.client, {
        scheduler: link.scheduler,
        metrics: collectTransportMetrics,
        logger: createEventLog({ level: LogLevel.Information, capacity: 16 })
      });
      const providerTransport = startTransport(link.provider, {
        metrics: collectTransportMetrics,
        scheduler: link.scheduler
      });
      const user = new UserChannel(clientTransport, NO_CHECKS);

      new CalculatorChannel(providerTransport, NO_CHECKS).use(new Adder());
      for (let round = 0; round < 6; round++) {
        link.deliver();
        await settle();
      }

      sampler.registerTransport(clientTransport);
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(received).toHaveLength(1));
      expect(received[0]!.logLines.some((line) => JSON.parse(line).kind === LogEventKind.SessionActivation)).toBe(true);

      // Send traffic, advance clock by 2 seconds, sample again.
      const reply = user.send(new Add({ a: 5n, b: 7n }));

      for (let round = 0; round < 6; round++) {
        link.deliver();
        await settle();
      }

      expect(await reply).toBe(12n);
      now = 3000;
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(received).toHaveLength(2));

      const rate = received[1]!.rates[0]!;

      expect(rate.sampleAgeMs).toBe(2000);
      expect(rate.recordsSubmittedPerSecond).toBeGreaterThan(0);
      expect(rate.bytesSubmittedPerSecond).toBeGreaterThan(0);

      // End transport cleanly and verify two-step shutdown drains cleanly.
      link.client.receiver?.handleDisconnect(ErrorCode.ClosedChannel);

      const report = await sampler.stop(200);

      expect(report.drained).toBe(true);
      expect(report.omittedEvents).toBe(0);
    } finally {
      await sink.stop(200);
    }
  });

  it('should bound shutdown when node worker is killed or hung and keep local end state', async () => {
    const hungSink = new NodeWorkerExportSink({
      maxSlots: 1,
      simulateDelayMs: 5000
    });

    try {
      const sampler = new Sampler({
        sink: hungSink,
        scheduleInterval: () => () => {}
      });
      const driver = new MemoryDriver();
      const transport = startTransport(driver, {
        metrics: collectTransportMetrics,
        logger: createEventLog({ level: LogLevel.Information, capacity: 8 })
      });
      const metricsReader = getTransportMetrics(transport)!;
      const logReader = takeLogReader(transport)!;

      new UserChannel(transport, NO_CHECKS);
      await settle();
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      sampler.registerTransportReaders(metricsReader, logReader);

      // Occupy the single worker slot with a slow batch, then disconnect and kill the worker.
      expect(sampler.sampleNow()).toBe(true);
      driver.disconnect();
      expect(logReader.unreadCount).toBeGreaterThan(0);

      await hungSink.terminateNow();
      await vi.waitFor(() => expect(hungSink.isFailed).toBe(true));

      const report = await sampler.stop(25);

      expect(report.drained).toBe(false);
      expect(report.omittedSamples).toBeGreaterThan(0);
      expect(report.omittedEvents).toBeGreaterThan(0);
      expect(hungSink.getStatistics().exportFailures).toBe(1);
      expect(hungSink.getStatistics().discardedBatches).toBe(1);

      // Local end state remains readable even though external delivery was lost!
      expect(metricsReader.read().state).toBe(SampleState.End);
      expect(metricsReader.read().endReason).toBe(ErrorCode.ConnectionLoss);
      expect(logReader.endDetails?.reason).toBe(ErrorCode.ConnectionLoss);
    } finally {
      await hungSink.stop(50);
    }
  });

  it('should preserve driver independence when worker fails a batch', async () => {
    const sink = new NodeWorkerExportSink({ maxSlots: 1, simulateFailure: true });

    try {
      const sampler = new Sampler({ sink, scheduleInterval: () => () => {} });
      const driver = new MemoryDriver();
      const transport = startTransport(driver, {
        metrics: collectTransportMetrics,
        logger: createEventLog({ level: LogLevel.Information, capacity: 8 })
      });

      new CalculatorChannel(transport, NO_CHECKS);
      await settle();
      driver.deliver(Role.Provider, NO_CONNECTION, open());
      await settle();

      sampler.registerTransport(transport);
      expect(sampler.sampleNow()).toBe(true);
      await vi.waitFor(() => expect(sink.getStatistics().exportFailures).toBe(1));
      expect(sink.getStatistics().inFlightSlots).toBe(0);
      expect(sink.getStatistics().discardedBatches).toBe(1);
    } finally {
      await sink.stop(100);
    }
  });
});
