import type { TransportGauges, TransportGaugeSource } from '@typeport/duplex-transport/observation';
import { vi } from 'vitest';

import { MetricsReader } from '../../src/reader.js';
import { TransportMetricsState } from '../../src/state.js';

export function createGauges(overrides: Partial<TransportGauges> = {}): TransportGauges {
  return {
    orderedBytes: 100,
    reservedBytes: 200,
    pendingStrategyBytes: 30,
    submittedRecordPending: false,
    waitingForCapacity: false,
    readPauseActive: false,
    readyDispatchWork: 2,
    attachedChannels: 3,
    ...overrides
  };
}

export function createTransportMetricsProbe(
  options: {
    transport?: string;
    tracksCompletion?: boolean;
    reportsSubmissionFailures?: boolean;
    gauges?: TransportGauges;
    reachable?: boolean;
  } = {}
) {
  let gauges = options.gauges ?? createGauges();
  let reachable = options.reachable ?? true;
  const readGauges = vi.fn((): TransportGauges => gauges);
  const source: TransportGaugeSource = { readGauges };
  const deref = vi.fn((): TransportGaugeSource | undefined => (reachable ? source : undefined));
  const state = new TransportMetricsState(
    options.transport ?? 'memory',
    options.tracksCompletion ?? true,
    options.reportsSubmissionFailures ?? true
  );
  const reader = new MetricsReader(state, {
    deref,
    [Symbol.toStringTag]: 'WeakRef'
  });

  return {
    state,
    reader,
    readGauges,
    deref,
    setGauges(next: TransportGauges): void {
      gauges = next;
    },
    setReachable(next: boolean): void {
      reachable = next;
    }
  };
}
