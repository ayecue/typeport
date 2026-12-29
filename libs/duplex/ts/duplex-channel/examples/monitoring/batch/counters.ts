import type { TransportMetrics } from '@typeport/duplex-metrics-transport';

/** The cumulative counters that rates are calculated from. */
export type TransportCounterSnapshot = Pick<
  TransportMetrics,
  'recordsReceived' | 'bytesReceived' | 'recordsSubmitted' | 'bytesSubmitted' | 'isSaturated'
>;
