import type { ErrorCode } from '@typeport/duplex-core';
import type { FailureCategory } from '@typeport/duplex-transport';
import type { TransportGauges, TransportObserver } from '@typeport/duplex-transport/observation';
import type { TransportMetrics, SampleState } from './snapshot.js';

export class TransportMetricsState implements TransportObserver {
  readonly #transport: string;
  readonly #tracksCompletion: boolean;
  readonly #reportsSubmissionFailures: boolean;
  #state: SampleState = 'live';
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
    if (this.#state !== 'live') return;
    this.#driverBytesLastObserved = bytes;
  }

  recordReceived(bytes: number): void {
    if (this.#state === 'ended') return;
    this.#recordsReceived = this.#increment(this.#recordsReceived);
    this.#bytesReceived = this.#add(this.#bytesReceived, bytes);
  }

  recordSubmitted(bytes: number): void {
    if (this.#state === 'ended') return;
    this.#recordsSubmitted = this.#increment(this.#recordsSubmitted);
    this.#bytesSubmitted = this.#add(this.#bytesSubmitted, bytes);
  }

  recordCompleted(): void {
    if (!this.#tracksCompletion || this.#state === 'ended') return;
    this.#recordsCompleted = this.#increment(this.#recordsCompleted);
  }

  recordSubmissionFailure(): void {
    if (!this.#reportsSubmissionFailures || this.#state === 'ended') return;
    this.#submissionFailures = this.#increment(this.#submissionFailures);
  }

  recordInvalidBatch(): void {
    if (this.#state === 'ended') return;
    this.#invalidBatches = this.#increment(this.#invalidBatches);
  }

  recordMalformedSlice(): void {
    if (this.#state === 'ended') return;
    this.#malformedSlices = this.#increment(this.#malformedSlices);
  }

  recordUnroutedSlice(): void {
    if (this.#state === 'ended') return;
    this.#unroutedSlices = this.#increment(this.#unroutedSlices);
  }

  recordCapacityRequest(): void {
    if (this.#state === 'ended') return;
    this.#capacityRequests = this.#increment(this.#capacityRequests);
  }

  recordReadPause(): void {
    if (this.#state === 'ended') return;
    this.#readPauses = this.#increment(this.#readPauses);
  }

  beginEnd(reason: ErrorCode, failureCategory: FailureCategory | undefined, gauges: TransportGauges): void {
    if (this.#state !== 'live') return;
    this.#state = 'ending';
    this.#endReason = reason;
    this.#failureCategory = failureCategory;
    this.#teardownGauges = gauges;
    if (failureCategory !== 'write' || !gauges.submittedRecordPending) return;
    this.recordSubmissionFailure();
  }

  finishEnd(): void {
    if (this.#state !== 'ending') return;
    this.#state = 'ended';
  }

  createSnapshot(liveGauges: TransportGauges | undefined): TransportMetrics {
    const isFinalizing = this.#state === 'ending' || this.#state === 'ended';
    let state: SampleState = this.#state;

    if (!isFinalizing) state = liveGauges === undefined ? 'detached' : 'live';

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
