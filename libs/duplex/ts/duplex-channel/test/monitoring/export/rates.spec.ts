import { describe, expect, it } from 'vitest';

import { ExportSetup } from '../../support/export.js';
import { CountedTransport } from '../../support/monitoring/counted-transport.js';

describe('transport rates', () => {
  it('should_calculate_rates_separately_for_owners_with_equal_local_ids', () => {
    const setup = new ExportSetup();
    const transports = [1_000_000, 10].map((bytes) => new CountedTransport(bytes));
    const samplers = transports.map(({ metrics }) => {
      const sampler = setup.createSampler();

      sampler.registerTransportReaders(metrics, undefined);
      sampler.sampleNow();

      return sampler;
    });

    setup.now = 2000;
    for (const transport of transports) transport.recordReceived(100);
    for (const sampler of samplers) sampler.sampleNow();

    const rates = setup.processed.flatMap((batch) => batch.rates);

    expect(rates.map((rate) => rate.localId)).toEqual([1, 1, 1, 1]);
    expect(rates.map((rate) => rate.bytesReceivedPerSecond)).toEqual([undefined, undefined, 50, 50]);
    expect(rates[2]!.ownerId).not.toBe(rates[3]!.ownerId);
  });

  it('should_mark_a_rate_unavailable_across_a_saturated_sample', () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const transport = new CountedTransport(10);

    sampler.registerTransportReaders(transport.metrics, undefined);
    sampler.sampleNow();
    transport.recordReceived(Number.MAX_SAFE_INTEGER);
    setup.now = 1000;
    sampler.sampleNow();

    const rate = setup.processed[1]!.rates[0]!;

    expect(rate.sampleAgeMs).toBe(1000);
    expect(rate.bytesReceivedPerSecond).toBeUndefined();
    expect(rate.recordsReceivedPerSecond).toBeUndefined();
  });

  it('should_cover_the_interval_since_the_previous_sample_after_a_failed_export', () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const transport = new CountedTransport(10);
    const emitBatch = setup.batches.push.bind(setup.batches);

    sampler.registerTransportReaders(transport.metrics, undefined);
    setup.batches.push = () => {
      throw new Error('the application sink failed');
    };

    sampler.sampleNow();
    setup.batches.push = emitBatch;
    transport.recordReceived(500);
    setup.now = 1000;
    sampler.sampleNow();
    expect(setup.sink.getStatistics()).toMatchObject({ completedBatches: 1, exportFailures: 1, discardedBatches: 1 });
    expect(setup.processed.at(-1)!.rates[0]!.bytesReceivedPerSecond).toBe(500);
  });
});
