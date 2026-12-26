import type { Transport } from '@typeport/duplex-transport';
import { defineObservation, type TransportMetricsFactory } from '@typeport/duplex-transport/observation';
import { MetricsReader } from './reader.js';
import { TransportMetricsState } from './state.js';

const readers = new WeakMap<object, MetricsReader>();

export const collectTransportMetrics: TransportMetricsFactory = defineObservation(
  'transport',
  (owner, source, transport, tracksCompletion, reportsFailures) => {
    const state = new TransportMetricsState(transport, tracksCompletion, reportsFailures);

    readers.set(owner, new MetricsReader(state, new WeakRef(source)));

    return state;
  }
);

export function getTransportMetrics(transport: Transport): MetricsReader | undefined {
  return readers.get(transport);
}
