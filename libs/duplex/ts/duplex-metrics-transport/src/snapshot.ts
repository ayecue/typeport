import type { SampleState } from '@typeport/duplex-transport/observation';
import type { ErrorCode } from '@typeport/duplex-core';
import type { FailureCategory } from '@typeport/duplex-transport';

export { SampleState } from '@typeport/duplex-transport/observation';

export interface TransportMetrics {
  readonly transport: string;
  readonly state: SampleState;
  readonly gaugesAtTeardownStart: boolean;
  readonly endReason: ErrorCode | undefined;
  readonly failureCategory: FailureCategory | undefined;
  readonly isSaturated: boolean;
  readonly recordsReceived: number;
  readonly bytesReceived: number;
  readonly recordsSubmitted: number;
  readonly bytesSubmitted: number;
  readonly recordsCompleted: number | undefined;
  readonly submissionFailures: number | undefined;
  readonly invalidBatches: number;
  readonly malformedSlices: number;
  readonly unroutedSlices: number;
  readonly capacityRequests: number;
  readonly readPauses: number;
  readonly orderedBytes: number | undefined;
  readonly reservedBytes: number | undefined;
  readonly pendingStrategyBytes: number | undefined;
  readonly driverBytesLastObserved: number | undefined;
  readonly submittedRecordPending: boolean | undefined;
  readonly waitingForCapacity: boolean | undefined;
  readonly readPauseActive: boolean | undefined;
  readonly readyDispatchWork: number | undefined;
  readonly attachedChannels: number | undefined;
}
