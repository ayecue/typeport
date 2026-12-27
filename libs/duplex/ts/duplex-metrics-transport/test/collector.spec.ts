import { ErrorCode } from '@typeport/duplex-core';
import { SampleState, ObservationFactory, type TransportGauges } from '@typeport/duplex-transport/observation';
import { describe, expect, it, vi } from 'vitest';

import { collectTransportMetrics } from '../src/index.js';
import { readMetrics } from './support/collector.js';

describe('collectTransportMetrics', () => {
  it('should register a reader only for the collected transport owner', () => {
    const create = ObservationFactory.resolve('transport', collectTransportMetrics)!;
    const owner = {};
    const other = {};
    const gauges: TransportGauges = {
      orderedBytes: 11,
      reservedBytes: 12,
      pendingStrategyBytes: 13,
      submittedRecordPending: true,
      waitingForCapacity: true,
      readPauseActive: false,
      readyDispatchWork: 4,
      attachedChannels: 2
    };
    const readGauges = vi.fn(() => gauges);

    expect(readMetrics(other)).toBeUndefined();

    const observer = create(owner, { readGauges }, 'tcp', true, false);

    const reader = readMetrics(owner);

    expect(reader).toBeDefined();
    expect(readMetrics(other)).toBeUndefined();

    observer.recordReceival(512);
    observer.recordCompletion();

    const snapshot = reader!.read();

    expect(snapshot).toMatchObject({
      transport: 'tcp',
      state: SampleState.Live,
      recordsReceived: 1,
      bytesReceived: 512,
      recordsCompleted: 1,
      submissionFailures: undefined,
      orderedBytes: 11,
      submittedRecordPending: true
    });
    expect(readGauges).toHaveBeenCalledOnce();
  });

  it('should declare transport scope and isolate distinct owners', () => {
    const create = ObservationFactory.resolve('transport', collectTransportMetrics)!;

    expect(() => ObservationFactory.resolve('channel' as 'transport', collectTransportMetrics)).toThrowError(
      new TypeError('expected a channel observation factory')
    );

    const gauges = (): TransportGauges => ({
      orderedBytes: 0,
      reservedBytes: 0,
      pendingStrategyBytes: 0,
      submittedRecordPending: false,
      waitingForCapacity: false,
      readPauseActive: false,
      readyDispatchWork: 0,
      attachedChannels: 0
    });
    const ownerA = {};
    const ownerB = {};
    const observerA = create(ownerA, { readGauges: gauges }, 'a', false, true);

    create(ownerB, { readGauges: gauges }, 'b', true, true);

    observerA.recordMalformedSlice();
    observerA.beginEnd(ErrorCode.ClosedChannel, undefined, gauges());
    observerA.finishEnd();

    expect(readMetrics(ownerA)!.read()).toMatchObject({
      transport: 'a',
      state: SampleState.End,
      endReason: ErrorCode.ClosedChannel,
      malformedSlices: 1
    });
    expect(readMetrics(ownerB)!.read()).toMatchObject({
      transport: 'b',
      state: SampleState.Live,
      malformedSlices: 0,
      endReason: undefined
    });
  });
});
