export interface ExportSinkStatistics {
  readonly inFlightSlots: number;
  readonly maxSlots: number;
  readonly completedBatches: number;
  readonly exportFailures: number;
  readonly discardedBatches: number;
  readonly isFailed: boolean;
}
