import type { ErrorCode } from '@typeport/duplex-core';
import type { FailureCategory } from './events.js';
import type { ObservationFactory } from './factory.js';

export interface TransportGauges {
  readonly orderedBytes: number;
  readonly reservedBytes: number;
  readonly pendingStrategyBytes: number;
  readonly submittedRecordPending: boolean;
  readonly waitingForCapacity: boolean;
  readonly readPauseActive: boolean;
  readonly readyDispatchWork: number;
  readonly attachedChannels: number;
}

export interface TransportGaugeSource {
  readGauges(): TransportGauges;
}

export interface TransportObserver {
  observeDriverBytes(bytes: number): void;
  recordReceived(bytes: number): void;
  recordSubmitted(bytes: number): void;
  recordCompleted(): void;
  recordSubmissionFailure(): void;
  recordInvalidBatch(): void;
  recordMalformedSlice(): void;
  recordUnroutedSlice(): void;
  recordCapacityRequest(): void;
  recordReadPause(): void;
  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined, gauges: TransportGauges): void;
  finishEnd(): void;
}

export type TransportMetricsFactory = ObservationFactory<
  'transport',
  (
    owner: object,
    source: TransportGaugeSource,
    transport: string,
    tracksCompletion: boolean,
    reportsFailures: boolean
  ) => TransportObserver
>;
