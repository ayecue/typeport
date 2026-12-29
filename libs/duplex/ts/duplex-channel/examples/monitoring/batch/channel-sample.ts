import type { ChannelMetrics } from '@typeport/duplex-metrics-channel';

export interface DetachedChannelSample {
  readonly localId: number;
  readonly sampleAgeMs: number;
  readonly metrics: ChannelMetrics;
}
