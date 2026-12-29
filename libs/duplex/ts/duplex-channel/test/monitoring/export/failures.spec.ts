import { collectTransportMetrics } from '@typeport/duplex-metrics-transport';
import { collectChannelMetrics } from '@typeport/duplex-metrics-channel';
import { createEventLog } from '@typeport/duplex-event-log';
import { describe, expect, it, vi } from 'vitest';

import { RegistrationStatus, type RegistrationHandle } from '../../../examples/monitoring/sampler/registration.js';
import { NodeWorkerExportSink } from '../../../examples/monitoring/sinks/worker/sink.js';
import type { LogReader } from '@typeport/duplex-event-log';
import { UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { NO_CHECKS } from '@typeport/duplex-test-support/harness/channel';
import { Collector } from '@typeport/duplex-test-support/collector';
import { ExportSetup } from '../../support/export.js';

describe('releasing readers once their sink is unavailable', () => {
  it('should release every registration on the next tick and keep its final counts', async () => {
    const setup = new ExportSetup();
    const stopTimer = vi.fn();
    let tick = (): void => {};

    const sampler = setup.createSampler({
      scheduleInterval: (_period, task) => {
        tick = task;

        return stopTimer;
      }
    });
    const transport = ExportSetup.createTransport({ metrics: collectTransportMetrics, logger: createEventLog() });
    const { log, reader } = ExportSetup.createLog(20);
    const handles = [
      sampler.registerTransport(transport),
      sampler.registerTransportReaders(undefined, reader),
      sampler.registerChannel(new UserChannel(transport, { ...NO_CHECKS, metrics: collectChannelMetrics }))
    ];

    tick();
    expect(handles.map((handle) => handle.status)).toEqual([
      RegistrationStatus.Registered,
      RegistrationStatus.Registered,
      RegistrationStatus.Registered
    ]);
    setup.sink.failSink();
    tick();

    const counts = { batchesSubmitted: 1, skippedTicks: 0, omittedSamples: 3, omittedEvents: 4 };

    expect(sampler.getStatistics()).toEqual({ registeredTransports: 0, registeredChannels: 0, ...counts });
    expect(sampler.hasActiveTimer).toBe(false);
    expect(stopTimer).toHaveBeenCalledOnce();
    expect(handles.map((handle) => handle.status)).toEqual([
      RegistrationStatus.Disabled,
      RegistrationStatus.Disabled,
      RegistrationStatus.Disabled
    ]);
    expect(sampler.registerTransport(ExportSetup.createTransport()).status).toBe(RegistrationStatus.Disabled);

    ExportSetup.recordEvents(log, 5);
    tick();
    for (const handle of handles) handle.unregister();
    expect(await sampler.stop()).toEqual({ drained: false, ...counts });
    expect(handles.map((handle) => handle.status)).toEqual([
      RegistrationStatus.Disabled,
      RegistrationStatus.Disabled,
      RegistrationStatus.Disabled
    ]);
  });

  it('should release every registration after the worker was terminated', async () => {
    const sink = new NodeWorkerExportSink({ simulateDelayMs: 60_000 });

    try {
      const sampler = ExportSetup.createManualSampler(sink, { intervalMs: 5, scheduleInterval: undefined });
      const handle = sampler.registerTransportReaders(undefined, ExportSetup.createLog(20).reader);

      await vi.waitFor(() => expect(sampler.getStatistics().batchesSubmitted).toBe(1));
      expect(sampler.hasActiveTimer).toBe(true);
      await sink.terminateNow();
      await vi.waitFor(() => expect(sampler.hasActiveTimer).toBe(false));
      expect(handle.status).toBe(RegistrationStatus.Disabled);
      expect(sampler.getStatistics().registeredTransports).toBe(0);
      expect(sink.getStatistics()).toMatchObject({ isFailed: true, exportFailures: 1, discardedBatches: 1 });
      expect(await sampler.stop()).toMatchObject({ drained: false, omittedSamples: 1, omittedEvents: 4 });
    } finally {
      await sink.stop(0);
    }
  });

  it('should release every registration after the sink stopped', async () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler();

    sampler.registerTransport(ExportSetup.createTransport());
    await setup.sink.stop();
    expect(sampler.sampleNow()).toBe(false);
    expect(sampler.getStatistics()).toMatchObject({ registeredTransports: 0, omittedSamples: 1, skippedTicks: 0 });
  });

  it.each([
    [RegistrationStatus.Disabled, true],
    [RegistrationStatus.Retired, false]
  ])('should collect the reader of a %s registration whose handle is kept', async (status, failsSink) => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const register = (): { handle: RegistrationHandle; reader: WeakRef<LogReader> } => {
      const { dispose, reader } = ExportSetup.createLog(1);

      dispose();

      return { handle: sampler.registerTransportReaders(undefined, reader), reader: new WeakRef(reader) };
    };

    const { handle, reader } = register();

    await collector.collect();
    expect(reader.deref()).toBeDefined();
    if (failsSink) setup.sink.failSink();
    sampler.sampleNow();
    expect(handle.status).toBe(status);
    await collector.collect();
    expect(reader.deref()).toBeUndefined();
    handle.unregister();
    expect(handle.status).toBe(status);
  });
});
