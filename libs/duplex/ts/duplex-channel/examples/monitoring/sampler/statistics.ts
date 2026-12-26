export interface SamplerStatistics {
  readonly registeredTransports: number;
  readonly registeredChannels: number;
  readonly batchesSubmitted: number;
  readonly skippedTicks: number;
  readonly omittedSamples: number;
  readonly omittedEvents: number;
}
