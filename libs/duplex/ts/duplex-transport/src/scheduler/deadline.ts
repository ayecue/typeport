import { handleError } from '@typeport/handle-error';

import type { Scheduler } from './contract.js';

/** Replacing or clearing a deadline invalidates its callback even if the scheduler couldn't cancel it. */
export class Deadline {
  readonly #scheduler: Scheduler;
  readonly #handleDeadline: () => void;
  #deadline = Infinity;
  #revision = 0;
  #cancelTimer: (() => void) | undefined;

  constructor(scheduler: Scheduler, handleDeadline: () => void) {
    this.#scheduler = scheduler;
    this.#handleDeadline = handleDeadline;
  }

  get time(): number {
    return this.#deadline;
  }

  schedule(deadline: number, delay: number): void {
    if (deadline === this.#deadline) return;

    const revision = ++this.#revision;
    const previous = this.#cancelTimer;

    this.#cancelTimer = undefined;
    this.#deadline = deadline;
    if (previous !== undefined) this.#cancel(previous);
    if (deadline === Infinity || this.#revision !== revision) return;

    let cancel: () => void;

    try {
      cancel = this.#scheduler.scheduleTimeout(Math.max(0, delay), () => {
        if (this.#revision !== revision) return;
        this.#revision++;
        this.#deadline = Infinity;
        this.#cancelTimer = undefined;
        this.#handleDeadline();
      });
    } catch (error) {
      // An inline callback can throw after scheduling the next deadline.
      if (this.#revision !== revision) throw error;
      this.#revision++;
      this.#deadline = Infinity;
      handleError(error, this);

      return;
    }

    if (this.#revision === revision) this.#cancelTimer = cancel;
    else this.#cancel(cancel);
  }

  clear(): void {
    this.schedule(Infinity, 0);
  }

  #cancel(cancel: () => void): void {
    try {
      cancel();
    } catch (error) {
      handleError(error, this);
    }
  }
}
