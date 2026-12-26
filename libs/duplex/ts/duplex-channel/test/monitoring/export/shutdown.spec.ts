import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { createEventLog } from '@typeport/duplex-event-log';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { CooperativeExportSink } from '../../../examples/monitoring/sinks/cooperative/sink.js';
import { UserChannel } from '../../calculator.client.generated.js';
import { NO_CHECKS, restoreMocksAndTimers } from '../../support/channel.js';
import { ExportSetup } from '../../support/export.js';

describe('stopping a sampler and its sink', () => {
  afterEach(restoreMocksAndTimers);

  it('should_submit_one_final_sample_for_a_live_transport_and_channel', async () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const transport = ExportSetup.createTransport({ metrics: collectTransportMetrics, logging: createEventLog() });

    sampler.registerTransport(transport);
    sampler.registerChannel(new UserChannel(transport, NO_CHECKS));

    const report = await sampler.stop(1000);

    expect(report).toEqual({
      drained: true,
      batchesSubmitted: 1,
      skippedTicks: 0,
      omittedSamples: 0,
      omittedEvents: 0
    });
    expect(setup.batches).toHaveLength(1);
    expect(transport.endReason).toBeUndefined();
  });

  it('should_rotate_final_samples_in_bounded_groups_without_repeating_any', async () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler({ maxTransportsPerTick: 2 });

    for (let index = 0; index < 5; index++) sampler.registerTransport(ExportSetup.createTransport());

    const report = await sampler.stop(1000);
    const localIds = setup.batches.map((batch) => batch.transports.map((sample) => sample.localId));

    expect(report).toMatchObject({ drained: true, batchesSubmitted: 3 });
    expect(localIds).toEqual([[1, 2], [3, 4], [5]]);
  });

  it('should_drain_remaining_events_without_repeating_metrics', async () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler();
    const metrics = getTransportMetrics(ExportSetup.createTransport());

    sampler.registerTransportReaders(metrics, ExportSetup.createLog(40).reader);

    const report = await sampler.stop(1000);
    const samples = setup.batches.map((batch) => batch.transports[0]!);

    expect(report).toMatchObject({ drained: true, omittedEvents: 0 });
    expect(samples.map((sample) => sample.events.length)).toEqual([16, 16, 8]);
    expect(samples.map((sample) => sample.metrics !== undefined)).toEqual([true, false, false]);
  });

  it('should_bound_the_turns_for_a_log_that_never_empties_and_report_its_events', async () => {
    const { log, reader } = ExportSetup.createLog(8, 8);
    const setup = new ExportSetup();
    const sampler = setup.createSampler({
      maxEventsPerTransport: 4,
      clock: () => {
        ExportSetup.recordEvents(log, 4);

        return 0;
      }
    });

    sampler.registerTransportReaders(undefined, reader);

    const report = await sampler.stop(10_000);

    expect(report).toMatchObject({ drained: false, batchesSubmitted: 2, omittedSamples: 0, omittedEvents: 4 });
  });

  it('should_omit_only_what_was_not_submitted_before_the_deadline', async () => {
    const setup = new ExportSetup();
    const sampler = setup.createSampler({ maxTransportsPerTick: 1 });

    sampler.registerTransportReaders(undefined, ExportSetup.createLog(20).reader);
    sampler.registerTransportReaders(undefined, ExportSetup.createLog(3).reader);

    const report = await sampler.stop(0);

    expect(report).toEqual({
      drained: false,
      batchesSubmitted: 1,
      skippedTicks: 0,
      omittedSamples: 1,
      omittedEvents: 7
    });
    expect(sampler.stop()).toBe(sampler.stop());
    expect(sampler.sampleNow()).toBe(false);
  });

  it('should_stop_emitting_queued_batches_at_the_deadline', async () => {
    let now = 0;
    let emitted = 0;

    vi.spyOn(performance, 'now').mockImplementation(() => now);

    const sink = new CooperativeExportSink({
      maxSlots: 3,
      emit: () => {
        emitted++;
        now += 60;
      }
    });

    sink.pause();
    for (let index = 0; index < 3; index++) {
      const sampler = ExportSetup.createManualSampler(sink);

      sampler.registerTransport(ExportSetup.createTransport());
      expect(sampler.sampleNow()).toBe(true);
    }

    const stopped = sink.stop(100);

    sink.resume();
    expect(emitted).toBe(0);
    await stopped;
    expect(sink.getStatistics()).toMatchObject({ completedBatches: 2, discardedBatches: 1, inFlightSlots: 0 });
    expect(sink.tryReserveSlot(1)).toBeUndefined();
  });
});
