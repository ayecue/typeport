import { getChannelMetrics, type ChannelMetricsReader } from '../../src/index.js';

export function readMetrics(owner: object): ChannelMetricsReader | undefined {
  return (getChannelMetrics as (channel: object) => ChannelMetricsReader | undefined)(owner);
}
