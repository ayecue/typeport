import { handleError } from '@typeport/handle-error';

import type { Driver } from '../../driver/contract.js';
import type { TransportObserver } from '../../monitoring/transport.js';
import type { Scheduler } from '../../scheduler/contract.js';
import type { RecordSubmission } from '../submission/record.js';

const CAPACITY_RETRY_MS = 10;

/** Records who waits for capacity, and polls a driver that doesn't report when it has capacity again. */
export class CapacityWakeup {
  readonly #driver: Driver;
  readonly #scheduler: Scheduler;
  readonly #submission: Pick<RecordSubmission, 'isPending' | 'failure'>;
  readonly #resume: () => void;
  readonly #metrics: TransportObserver | undefined;
  #isRequested = false;
  #retryDelivery: (() => void) | undefined;
  #retryRecord: (() => void) | undefined;
  #retry: { cancel?: () => void } | undefined;

  constructor(
    driver: Driver,
    scheduler: Scheduler,
    submission: Pick<RecordSubmission, 'isPending' | 'failure'>,
    resume: () => void,
    metrics?: TransportObserver
  ) {
    this.#driver = driver;
    this.#scheduler = scheduler;
    this.#submission = submission;
    this.#resume = resume;
    this.#metrics = metrics;
  }

  get isRequested(): boolean {
    return this.#isRequested;
  }

  get isRecordWaiting(): boolean {
    return this.#retryRecord !== undefined;
  }

  request(): void {
    if (this.#submission.failure !== undefined) return;
    this.recordRequest();
    this.#scheduleRetry();
  }

  /** Records the request without a retry, for a caller that schedules the resumption itself. */
  recordRequest(): void {
    if (this.#isRequested) return;
    this.#isRequested = true;
    this.#metrics?.recordCapacityRequest();
  }

  cancelRequest(): void {
    this.#isRequested = false;
    this.#cancelUnusedTimer();
  }

  setDeliveryRetry(retry: (() => void) | undefined): void {
    this.#retryDelivery = retry;
    if (retry) this.#scheduleRetry();
    else this.#cancelUnusedTimer();
  }

  waitForRecord(retry: () => void): void {
    this.#retryRecord = retry;
    this.#scheduleRetry();
  }

  resumeRecord(): void {
    if (this.#retryRecord === undefined) return;
    this.#retryRecord = undefined;
    this.#cancelUnusedTimer();
  }

  scheduleResume(): void {
    let hasStarted = false;

    try {
      this.#scheduler.defer(() => {
        hasStarted = true;
        this.#resume();
      });
    } catch (error) {
      if (hasStarted) throw error;
      handleError(error, this);
    }
  }

  clear(): void {
    this.#retryDelivery = undefined;
    this.#retryRecord = undefined;
    this.cancelRequest();
  }

  #scheduleRetry(): void {
    if (this.#submission.isPending || this.#driver.notifiesCapacity) return this.#cancelTimer();
    // A synchronous notification from the driver can satisfy the request during the probe.
    if (!this.#isRequested && !this.#retryRecord && !this.#retryDelivery) return;
    if (this.#retry || this.#submission.failure !== undefined) return;

    const retry: { cancel?: () => void } = {};

    this.#retry = retry;
    try {
      retry.cancel = this.#scheduler.scheduleTimeout(CAPACITY_RETRY_MS, () => {
        if (this.#retry !== retry) return;
        this.#retry = undefined;

        const retryOutput = this.#retryRecord ?? this.#retryDelivery;

        if (retryOutput) retryOutput();
        else this.#resume();
      });
    } catch (error) {
      if (this.#retry !== retry) throw error;
      this.#retry = undefined;
      handleError(error, this);

      return;
    }

    if (this.#retry === retry) return;
    retry.cancel();
  }

  #cancelUnusedTimer(): void {
    if (this.#isRequested || this.#retryDelivery || this.#retryRecord) return;
    this.#cancelTimer();
  }

  #cancelTimer(): void {
    const retry = this.#retry;

    this.#retry = undefined;
    retry?.cancel?.();
  }
}
