import { RegistrationStatus } from '../../../examples/monitoring/sampler/registration.js';
import { SampleState } from '@typeport/duplex-transport/observation';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { describe, expect, it } from 'vitest';

import { Collector } from '@typeport/duplex-test-support/collector';
import { ExportSetup } from '../../support/export.js';

describe('retiring transports that ended without an observed end', () => {
  it('should retire a detached transport after its log is drained', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const metrics = getTransportMetrics(ExportSetup.createTransport())!;
    const { reader: log } = ExportSetup.createLog(20);

    await collector.collect();
    expect(metrics.read().state).toBe(SampleState.Detached);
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
    ['logger only', { logger: createEventLog() }],
    ['metrics and logger', { metrics: collectTransportMetrics, logger: createEventLog() }]
  ])('should retire a collected transport with %s', async (_name, options) => {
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

  it('should retire a collected transport registered by its log reader alone', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const register = (): void => {
      sampler.registerTransportReaders(
        undefined,
        takeLogReader(ExportSetup.createTransport({ logger: createEventLog() }))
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

  it('should keep a log registered without its transport until it ends', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const { dispose, reader } = ExportSetup.createLog(1);
    const handle = sampler.registerTransportReaders(undefined, reader);

    await collector.collect();
    sampler.sampleNow();
    expect(handle.status).toBe(RegistrationStatus.Registered);
    dispose();
    expect(reader.isEnded).toBe(true);
    sampler.sampleNow();
    expect(handle.status).toBe(RegistrationStatus.Retired);
  });

  it('should keep a live transport with logger only', async () => {
    const collector = new Collector();
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const transport = ExportSetup.createTransport({ logger: createEventLog() });

    sampler.registerTransportReaders(undefined, takeLogReader(transport));
    await collector.collect();
    sampler.sampleNow();
    expect(sampler.getStatistics().registeredTransports).toBe(1);
    expect(transport.endReason).toBeUndefined();
  });
});
