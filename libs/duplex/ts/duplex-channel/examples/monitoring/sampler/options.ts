import type { ExportSink } from '../sinks/sink.js';

export interface SamplerOptions {
  readonly sink: ExportSink;
  /** Also how long a shared sink waits for this sampler's turn. Set it when calling `sampleNow` manually too. */
  readonly intervalMs?: number;
  readonly maxTransports?: number;
  readonly maxChannels?: number;
  readonly maxTransportsPerTick?: number;
  readonly maxEventsPerTransport?: number;
  readonly maxChannelsPerTick?: number;
  readonly detailedChannelMetrics?: boolean;
  readonly clock?: () => number;
  readonly scheduleInterval?: (periodMs: number, task: () => void) => () => void;
}
