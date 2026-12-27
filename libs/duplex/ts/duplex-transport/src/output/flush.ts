import { handleError } from '@typeport/handle-error';

import type { Driver } from '../driver/contract.js';
import type { Hub } from '../hub/runtime.js';
import type { Scheduler } from '../scheduler/contract.js';

export const SETTLE_ROUNDS = 1024;

/** Delays a flush so that writes made in quick succession share a batch. */
enum StreamFlush {
  Requested,
  Scheduled
}

export class FlushSchedule {
  readonly #driver: Driver;
  readonly #scheduler: Scheduler;
  readonly #hub: Hub;
  readonly #flush: (isDeferred: boolean) => void;
  #scheduleDepth = 0;
  #isScheduled = false;
  #isAfterEvent = false;
  #isPrompt = false;
  #streamFlush: StreamFlush | undefined;
  #writeCount = 0;
  #settledWriteCount = 0;
  #settleRounds = 0;
  /** Changes when a flush is scheduled, a scheduled task starts or the schedule is cleared. */
  #revision = 0;
  readonly #settleTask = (): void => this.#settle();
  readonly #streamTask = (): void => {
    if (this.#streamFlush !== StreamFlush.Scheduled) return;
    this.#revision++;
    this.#flush(this.#scheduleDepth === 0);
  };

  readonly #eventTask = (): void => {
    this.#isAfterEvent = false;
    this.schedule();
  };

  constructor(driver: Driver, scheduler: Scheduler, hub: Hub, flush: (isDeferred: boolean) => void) {
    this.#driver = driver;
    this.#scheduler = scheduler;
    this.#hub = hub;
    this.#flush = flush;
  }

  recordStreamWrite(): void {
    this.#streamFlush ??= StreamFlush.Requested;
  }

  recordWrite(isFull: boolean): void {
    this.#writeCount++;
    // A chain of awaited sends can defer the driver's flush indefinitely by
    // adding microtasks, so limit the number of deferrals too.
    if (
      isFull ||
      (this.#streamFlush === StreamFlush.Scheduled && this.#writeCount - this.#settledWriteCount >= SETTLE_ROUNDS)
    )
      this.#flush(false);
    else if (this.#hub.inEvent) {
      if (this.#isScheduled || this.#isAfterEvent) return;
      this.#isAfterEvent = true;
      this.#hub.scheduleAfterEvent(this.#eventTask);
    } else this.schedule();
  }

  /** Returns false if this turn had a prompt flush already. */
  tryBeginPrompt(): boolean {
    if (this.#isPrompt) return false;
    this.#isPrompt = true;

    return true;
  }

  schedule(): void {
    if (this.#isScheduled) return;
    this.#isScheduled = true;
    this.#settledWriteCount = this.#writeCount;
    this.#settleRounds = 0;

    const revision = ++this.#revision;

    // An inline scheduler still has a caller to receive a strategy exception.
    this.#scheduleDepth++;
    try {
      this.#scheduler.defer(this.#settleTask);
    } catch (error) {
      this.#handleFailure(error, revision);
      this.#scheduleFallback(revision);
    } finally {
      this.#scheduleDepth--;
    }
  }

  clear(): void {
    this.#revision++;
    this.#isScheduled = false;
    this.#streamFlush = undefined;
  }

  // Capturing the revision in schedule() can make V8 allocate a context even when defer succeeds.
  #scheduleFallback(revision: number): void {
    // Finish the commit before the driver can reply. A later write or an explicit flush supersedes this task.
    queueMicrotask(() => {
      if (this.#revision !== revision) return;
      this.#flush(true);
    });
  }

  #settle(): void {
    this.#isPrompt = false;
    if (!this.#isScheduled) return;

    const revision = ++this.#revision;

    if (this.#streamFlush !== undefined && this.#driver.deferStreamFlush !== undefined) {
      if (this.#streamFlush === StreamFlush.Scheduled) return;
      this.#streamFlush = StreamFlush.Scheduled;
      try {
        this.#driver.deferStreamFlush(this.#streamTask);
      } catch (error) {
        this.#handleFailure(error, revision);
        this.#flush(this.#scheduleDepth === 0);
      }

      return;
    }

    if (this.#writeCount !== this.#settledWriteCount && this.#settleRounds < SETTLE_ROUNDS) {
      this.#settledWriteCount = this.#writeCount;
      this.#settleRounds++;
      try {
        this.#scheduler.defer(this.#settleTask);
      } catch (error) {
        this.#handleFailure(error, revision);
        this.#flush(this.#scheduleDepth === 0);
      }

      return;
    }

    this.#flush(this.#scheduleDepth === 0);
  }

  /** Once the revision changes, the error can come from the flush, and the flags can belong to a later schedule. */
  #handleFailure(error: unknown, revision: number): void {
    if (this.#revision !== revision) throw error;
    this.#isScheduled = false;
    if (this.#streamFlush === StreamFlush.Scheduled) this.#streamFlush = StreamFlush.Requested;
    handleError(error, this);
  }
}
