export interface SamplerShutdownReport {
  /** Every final sample and event was submitted. The sink reports what it discarded afterwards. */
  readonly drained: boolean;
  readonly batchesSubmitted: number;
  readonly skippedTicks: number;
  /** Transports and channels without a submitted final sample. */
  readonly omittedSamples: number;
  readonly omittedEvents: number;
}
