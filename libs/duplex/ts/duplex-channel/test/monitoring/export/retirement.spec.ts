import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { describe, expect, it } from 'vitest';

import { Collector } from '../../../../test/support/collector.mjs';
import { ExportSetup } from '../../support/export.js';

describe('retiring transports that ended without an observed end', () => {
  it('should_retire_a_detached_transport_after_its_log_is_drained', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const metrics = getTransportMetrics(ExportSetup.createTransport())!;
    const { reader: log } = ExportSetup.createLog(20);

    await collector.collect();
    expect(metrics.read().state).toBe('detached');
    expect(log.isDetached).toBe(false);
    sampler.registerTransportReaders(metrics, log);
    sampler.sampleNow();
    expect(log.isEnded).toBe(false);
    expect(sampler.getStatistics().registeredTransports).toBe(1);
    sampler.sampleNow();
    expect(setup.batches.map((batch) => batch.transports[0]!.events.length)).toEqual([16, 4]);
    expect(sampler.getStatistics().registeredTransports).toBe(0);
    expect(sampler.hasActiveTimer).toBe(false);
  });

  it.each([
    ['logging_only', { logging: createEventLog() }],
    ['metrics_and_logging', { metrics: collectTransportMetrics, logging: createEventLog() }]
  ])('should_retire_a_collected_transport_with_%s', async (_name, options) => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const register = (): void => {
      sampler.registerTransport(ExportSetup.createTransport(options));
    };

    register();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(1);
    await collector.collect();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(0);
    expect(sampler.hasActiveTimer).toBe(false);
  });

  it('should_retire_a_collected_transport_registered_by_its_log_reader_alone', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const register = (): void => {
      sampler.registerTransportReaders(
        undefined,
        takeLogReader(ExportSetup.createTransport({ logging: createEventLog() }))
      );
    };

    register();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(1);
    await collector.collect();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(0);
    expect(sampler.hasActiveTimer).toBe(false);
  });

  it('should_keep_a_log_registered_without_its_transport_until_it_ends', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const { dispose, reader } = ExportSetup.createLog(1);
    const handle = sampler.registerTransportReaders(undefined, reader);

    await collector.collect();
    sampler.sampleNow();
    expect(handle.status).toBe('registered');
    dispose();
    expect(reader.isEnded).toBe(true);
    sampler.sampleNow();
    expect(handle.status).toBe('retired');
  });

  it('should_keep_a_live_transport_with_logging_only', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const transport = ExportSetup.createTransport({ logging: createEventLog() });

    sampler.registerTransportReaders(undefined, takeLogReader(transport));
    await collector.collect();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(1);
    expect(transport.endReason).toBeUndefined();
  });
});
