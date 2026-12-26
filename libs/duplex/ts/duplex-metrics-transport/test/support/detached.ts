import type { TransportObserver } from '@typeport/duplex-transport/observation';
import { MetricsReader } from '../../src/reader.js';
import { TransportMetricsState } from '../../src/state.js';

/** Simulate a collected gauge source without waiting for garbage collection. */
export function createDetachedTransportMetrics(): { state: TransportObserver; reader: MetricsReader } {
  const state = new TransportMetricsState('memory', true, true);
  const reader = new MetricsReader(state, { deref: () => undefined, [Symbol.toStringTag]: 'WeakRef' });

  return { state, reader };
}
