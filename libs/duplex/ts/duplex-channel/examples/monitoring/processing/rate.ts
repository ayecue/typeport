export interface TransportRate {
  readonly ownerId: number;
  readonly localId: number;
  readonly transport: string;
  readonly sampleAgeMs: number;
  readonly recordsReceivedPerSecond: number | undefined;
  readonly bytesReceivedPerSecond: number | undefined;
  readonly recordsSubmittedPerSecond: number | undefined;
  readonly bytesSubmittedPerSecond: number | undefined;
}
