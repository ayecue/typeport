import type { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory } from '@typeport/duplex-transport';
import type { TransportGauges, TransportObserver } from '@typeport/duplex-transport/observation';
import { type TransportMetrics, SampleState } from './snapshot.js';

export class TransportMetricsState implements TransportObserver {
  readonly #transport: string;
  readonly #tracksCompletion: boolean;
  readonly #reportsSubmissionFailures: boolean;
  #state: SampleState = SampleState.Live;
  #endReason: ErrorCode | undefined;
  #failureCategory: FailureCategory | undefined;
  #isSaturated = false;
  #recordsReceived = 0;
  #bytesReceived = 0;
  #recordsSubmitted = 0;
  #bytesSubmitted = 0;
  #recordsCompleted = 0;
  #submissionFailures = 0;
  #invalidBatches = 0;
  #malformedSlices = 0;
  #unroutedSlices = 0;
  #capacityRequests = 0;
  #readPauses = 0;
  #driverBytesLastObserved: number | undefined;
  #teardownGauges: TransportGauges | undefined;

  constructor(transport: string, tracksCompletion: boolean, reportsSubmissionFailures: boolean) {
    this.#transport = transport;
    this.#tracksCompletion = tracksCompletion;
    this.#reportsSubmissionFailures = reportsSubmissionFailures;
  }

  get state(): SampleState {
    return this.#state;
  }

  observeDriverBytes(bytes: number): void {
    if (this.#state !== SampleState.Live) return;
    this.#driverBytesLastObserved = bytes;
  }

  recordReceival(bytes: number): void {
    if (this.#state === SampleState.End) return;
    this.#recordsReceived = this.#increment(this.#recordsReceived);
    this.#bytesReceived = this.#add(this.#bytesReceived, bytes);
  }

  recordSubmit(bytes: number): void {
    if (this.#state === SampleState.End) return;
    this.#recordsSubmitted = this.#increment(this.#recordsSubmitted);
    this.#bytesSubmitted = this.#add(this.#bytesSubmitted, bytes);
  }

  recordCompletion(): void {
    if (!this.#tracksCompletion || this.#state === SampleState.End) return;
    this.#recordsCompleted = this.#increment(this.#recordsCompleted);
  }

  recordSubmissionFailure(): void {
    if (!this.#reportsSubmissionFailures || this.#state === SampleState.End) return;
    this.#submissionFailures = this.#increment(this.#submissionFailures);
  }

  recordInvalidBatch(): void {
    if (this.#state === SampleState.End) return;
    this.#invalidBatches = this.#increment(this.#invalidBatches);
  }

  recordMalformedSlice(): void {
    if (this.#state === SampleState.End) return;
    this.#malformedSlices = this.#increment(this.#malformedSlices);
  }

  recordUnroutedSlice(): void {
    if (this.#state === SampleState.End) return;
    this.#unroutedSlices = this.#increment(this.#unroutedSlices);
  }

  recordCapacityRequest(): void {
    if (this.#state === SampleState.End) return;
    this.#capacityRequests = this.#increment(this.#capacityRequests);
  }

  recordReadPause(): void {
    if (this.#state === SampleState.End) return;
    this.#readPauses = this.#increment(this.#readPauses);
  }

  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined, gauges: TransportGauges): void {
    if (this.#state !== SampleState.Live) return;
    this.#state = SampleState.EndTransition;
    this.#endReason = reason;
    this.#failureCategory = failureCategory;
    this.#teardownGauges = gauges;
    if (failureCategory !== FailureCategory.Write || !gauges.submittedRecordPending) return;
    this.recordSubmissionFailure();
  }

  finishEnd(): void {
    if (this.#state !== SampleState.EndTransition) return;
    this.#state = SampleState.End;
  }

  createSnapshot(liveGauges: TransportGauges | undefined): TransportMetrics {
    const isFinalizing = this.#state === SampleState.EndTransition || this.#state === SampleState.End;
    let state: SampleState = this.#state;

    if (!isFinalizing) state = liveGauges === undefined ? SampleState.Detached : SampleState.Live;

    const gauges = isFinalizing ? this.#teardownGauges : liveGauges;

    return {
      transport: this.#transport,
      state,
      gaugesAtTeardownStart: isFinalizing,
      endReason: this.#endReason,
      failureCategory: this.#failureCategory,
      isSaturated: this.#isSaturated,
      recordsReceived: this.#recordsReceived,
      bytesReceived: this.#bytesReceived,
      recordsSubmitted: this.#recordsSubmitted,
      bytesSubmitted: this.#bytesSubmitted,
      recordsCompleted: this.#tracksCompletion ? this.#recordsCompleted : undefined,
      submissionFailures: this.#reportsSubmissionFailures ? this.#submissionFailures : undefined,
      invalidBatches: this.#invalidBatches,
      malformedSlices: this.#malformedSlices,
      unroutedSlices: this.#unroutedSlices,
      capacityRequests: this.#capacityRequests,
      readPauses: this.#readPauses,
      orderedBytes: gauges?.orderedBytes,
      reservedBytes: gauges?.reservedBytes,
      pendingStrategyBytes: gauges?.pendingStrategyBytes,
      driverBytesLastObserved: this.#driverBytesLastObserved,
      submittedRecordPending: gauges?.submittedRecordPending,
      waitingForCapacity: gauges?.waitingForCapacity,
      readPauseActive: gauges?.readPauseActive,
      readyDispatchWork: gauges?.readyDispatchWork,
      attachedChannels: gauges?.attachedChannels
    };
  }

  #increment(current: number): number {
    if (current >= Number.MAX_SAFE_INTEGER) {
      this.#isSaturated = true;

      return Number.MAX_SAFE_INTEGER;
    }

    return current + 1;
  }

  #add(current: number, delta: number): number {
    if (delta <= 0) return current;
    if (current >= Number.MAX_SAFE_INTEGER - delta) {
      this.#isSaturated = true;

      return Number.MAX_SAFE_INTEGER;
    }

    return current + delta;
  }
}
