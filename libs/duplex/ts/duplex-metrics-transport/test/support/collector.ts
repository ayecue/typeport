import { getTransportMetrics, type MetricsReader } from '../../src/index.js';

export function readMetrics(owner: object): MetricsReader | undefined {
  return (getTransportMetrics as (transport: object) => MetricsReader | undefined)(owner);
}
