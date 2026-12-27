import { SampleState } from '@typeport/duplex-transport/observation';
import { metrics } from '@opentelemetry/api';
import { DataPointType } from '@opentelemetry/sdk-metrics';
import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it, vi } from 'vitest';
import { observeChannelMetrics, observeTransportMetrics, SCOPE_NAME } from '../src/index.js';
import { Collector } from '@typeport/duplex-test-support/collector';
import { Add } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { settle } from '@typeport/duplex-test-support/harness/channel';
import { CHANNEL_COUNTERS, CHANNEL_GAUGES, TRANSPORT_COUNTERS, TRANSPORT_GAUGES } from './support/instruments.js';
import { MetricCapture } from './support/metrics/capture.js';
import { Peers } from './support/peers.js';
import { TrackedTransport } from './support/transport.js';

describe('OpenTelemetry metrics', () => {
  it('should export the available transport fields with their units and values', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { reader } = new TrackedTransport();

    observeTransportMetrics(meter, reader);
    await settle();

    const sample = await cumulative.collect();
    const snapshot = reader.read();
    const units = { ...TRANSPORT_COUNTERS, ...TRANSPORT_GAUGES };

    expect(snapshot.recordsCompleted).toBeGreaterThan(0);
    expect(snapshot.submissionFailures).toBeUndefined();
    expect(sample.scopes).toEqual([SCOPE_NAME]);
    expect(sample.names).toEqual(
      Object.keys(units)
        .map((name) => `typeport.duplex.transport.${name}`)
        .sort()
    );

    for (const [name, unit] of Object.entries(units)) {
      const field = name.replace(/_(.)/g, (_, letter: string) => letter.toUpperCase()) as keyof typeof snapshot;
      const metric = sample.find(`transport.${name}`)!;

      expect(metric.descriptor.unit).toBe(unit);
      expect(metric.dataPointType).toBe(name in TRANSPORT_COUNTERS ? DataPointType.SUM : DataPointType.GAUGE);
      if (metric.dataPointType === DataPointType.SUM) expect(metric.isMonotonic).toBe(true);
      expect(sample.getPoints(`transport.${name}`)).toEqual([{ value: Number(snapshot[field]), attributes: {} }]);
    }
  });

  it('should omit completed records when the driver does not track writes', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { user, clientMetrics } = new Peers();

    observeTransportMetrics(meter, clientMetrics);
    await user.send(new Add({ a: 1n, b: 2n }));

    const sample = await cumulative.collect();

    expect(sample.find('transport.records_completed')).toBeUndefined();
    expect(sample.find('transport.submission_failures')).toBeUndefined();
    expect(sample.getValues('transport.records_submitted')).toEqual([clientMetrics.read().recordsSubmitted]);
  });

  it('should count each record once across readers, registrations and collections', async () => {
    const { meter, cumulative, delta } = new MetricCapture();
    const { user, clientMetrics, providerMetrics } = new Peers();
    const countBytes = (): number => clientMetrics.read().bytesReceived + providerMetrics.read().bytesReceived;

    for (const reader of [clientMetrics, providerMetrics, clientMetrics]) observeTransportMetrics(meter, reader);
    await user.send(new Add({ a: 1n, b: 2n }));

    const firstBytes = countBytes();

    expect((await cumulative.collect()).getValues('transport.bytes_received')).toEqual([firstBytes]);
    expect((await cumulative.collect()).getValues('transport.bytes_received')).toEqual([firstBytes]);
    expect((await delta.collect()).getValues('transport.bytes_received')).toEqual([firstBytes]);

    await user.send(new Add({ a: 3n, b: 4n }));

    const secondBytes = countBytes();
    const sample = await cumulative.collect();

    expect(secondBytes).toBeGreaterThan(firstBytes);
    expect(sample.getValues('transport.bytes_received')).toEqual([secondBytes]);
    expect(sample.getValues('transport.attached_channels')).toEqual([2]);
    expect((await delta.collect()).getValues('transport.bytes_received')).toEqual([secondBytes - firstBytes]);
  });

  it('should observe a reader until its last registration is disposed', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { user, clientMetrics } = new Peers();
    const first = observeTransportMetrics(meter, clientMetrics);
    const second = observeTransportMetrics(meter, clientMetrics);

    await user.send(new Add({ a: 1n, b: 2n }));
    first.dispose();
    first.dispose();
    await user.send(new Add({ a: 3n, b: 4n }));

    const sample = await cumulative.collect();

    expect(sample.getValues('transport.attached_channels')).toEqual([1]);
    expect(sample.getValues('transport.records_submitted')).toEqual([clientMetrics.read().recordsSubmitted]);

    await user.send(new Add({ a: 5n, b: 6n }));
    second.dispose();

    const final = await cumulative.collect();

    expect(final.getValues('transport.attached_channels')).toEqual([0]);
    expect(final.getValues('transport.records_submitted')).toEqual([clientMetrics.read().recordsSubmitted]);

    const third = observeTransportMetrics(meter, clientMetrics);

    second.dispose();
    expect((await cumulative.collect()).getValues('transport.attached_channels')).toEqual([1]);
    third.dispose();
  });

  it('should sum flags across live transports', async () => {
    const { meter, cumulative } = new MetricCapture();

    for (const [index, state] of ([SampleState.Live, SampleState.Live, SampleState.End] as const).entries()) {
      const { reader } = new TrackedTransport();
      const snapshot = reader.read();

      vi.spyOn(reader, 'read').mockReturnValue({
        ...snapshot,
        state,
        submittedRecordPending: true,
        waitingForCapacity: index !== 1,
        readPauseActive: false
      });
      observeTransportMetrics(meter, reader);
    }

    const sample = await cumulative.collect();

    expect(sample.getValues('transport.submitted_record_pending')).toEqual([2]);
    expect(sample.getValues('transport.waiting_for_capacity')).toEqual([1]);
    expect(sample.getValues('transport.read_pause_active')).toEqual([0]);
  });

  it('should retain the counts of an ended transport and omit its gauges', async () => {
    const { meter, cumulative } = new MetricCapture();
    const first = new TrackedTransport();

    observeTransportMetrics(meter, first.reader);
    await settle();
    first.driver.disconnect();

    const { state, orderedBytes, recordsSubmitted } = first.reader.read();

    expect(state).toBe(SampleState.End);
    expect(orderedBytes).toBeDefined();
    expect(recordsSubmitted).toBeGreaterThan(0);

    const snapshot = await cumulative.collect();

    expect(snapshot.getValues('transport.records_submitted')).toEqual([recordsSubmitted]);
    for (const name of Object.keys(TRANSPORT_GAUGES)) expect(snapshot.find(`transport.${name}`)).toBeUndefined();

    const second = new TrackedTransport();

    observeTransportMetrics(meter, second.reader);
    observeTransportMetrics(meter, first.reader);
    await settle();

    const sample = await cumulative.collect();

    expect(sample.getValues('transport.records_submitted')).toEqual([
      recordsSubmitted + second.reader.read().recordsSubmitted
    ]);
    expect(sample.getValues('transport.attached_channels')).toEqual([1]);
  });

  it('should export the final counts of a detached transport without gauges', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { reader } = new TrackedTransport();
    const snapshot = reader.read();

    vi.spyOn(reader, 'read').mockReturnValue({
      ...snapshot,
      state: SampleState.Detached,
      bytesReceived: 100,
      driverBytesLastObserved: 7
    });
    observeTransportMetrics(meter, reader);

    const sample = await cumulative.collect();

    expect(sample.getValues('transport.bytes_received')).toEqual([100]);
    expect(sample.find('transport.driver_bytes_last_observed')).toBeUndefined();
  });

  it('should separate channels by role', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { user, userMetrics, calculatorMetrics } = new Peers();

    observeChannelMetrics(meter, userMetrics);
    observeChannelMetrics(meter, calculatorMetrics);
    await user.send(new Add({ a: 1n, b: 2n }));

    const sample = await cumulative.collect();
    const client = { 'typeport.duplex.role': 'client' };
    const provider = { 'typeport.duplex.role': 'provider' };

    expect(sample.names).toEqual(
      [...CHANNEL_COUNTERS, ...CHANNEL_GAUGES].map((name) => `typeport.duplex.channel.${name}`).sort()
    );
    expect(sample.getPoints('channel.sessions_started')).toEqual([
      { value: 1, attributes: client },
      { value: 1, attributes: provider }
    ]);
    expect(sample.getPoints('channel.waiting_for_credit')).toEqual([
      { value: 0, attributes: client },
      { value: 0, attributes: provider }
    ]);

    user.close(ErrorCode.ClosedChannel);
    await expect.poll(() => calculatorMetrics.read().sessionsEnded).toBe(1);
    expect((await cumulative.collect()).getPoints('channel.sessions_ended')).toEqual([
      { value: 1, attributes: client },
      { value: 1, attributes: provider }
    ]);
  });

  it('should stop reading after disposal and resume without counting twice', async () => {
    const { meter, cumulative } = new MetricCapture();
    const { user, clientMetrics } = new Peers();
    const observation = observeTransportMetrics(meter, clientMetrics);

    await user.send(new Add({ a: 1n, b: 2n }));

    const recordsAtDisposal = clientMetrics.read().recordsSubmitted;

    observation.dispose();
    observation.dispose();
    await user.send(new Add({ a: 3n, b: 4n }));

    const snapshot = await cumulative.collect();

    expect(snapshot.getValues('transport.records_submitted')).toEqual([recordsAtDisposal]);
    expect(snapshot.find('transport.attached_channels')).toBeUndefined();

    observeTransportMetrics(meter, clientMetrics);
    expect((await cumulative.collect()).getValues('transport.records_submitted')).toEqual([
      clientMetrics.read().recordsSubmitted
    ]);
  });

  it('should not keep an observed transport alive', async () => {
    const { meter, cumulative } = new MetricCapture();
    const collector = new Collector();
    const createObservedTransport = (): WeakRef<object> => {
      const { transport, reader } = new TrackedTransport();

      observeTransportMetrics(meter, reader);

      return new WeakRef(transport);
    };

    const transport = createObservedTransport();

    await expect
      .poll(async () => {
        await collector.collect();

        return transport.deref();
      })
      .toBeUndefined();

    const sample = await cumulative.collect();

    expect(sample.getValues('transport.records_submitted')).toHaveLength(1);
    expect(sample.find('transport.attached_channels')).toBeUndefined();
  });

  it('should release ended readers when no SDK collects metrics', async () => {
    const meter = metrics.getMeter(SCOPE_NAME);
    const collector = new Collector();
    const observeEndedTransport = (): WeakRef<object> => {
      const { reader, driver } = new TrackedTransport();

      driver.disconnect();
      observeTransportMetrics(meter, reader);

      return new WeakRef(reader);
    };

    const readers = Array.from({ length: 1000 }, observeEndedTransport);

    await expect
      .poll(async () => {
        await collector.collect();

        return readers.filter((reader) => reader.deref() !== undefined).length;
      })
      .toBeLessThanOrEqual(64);
  });
});
