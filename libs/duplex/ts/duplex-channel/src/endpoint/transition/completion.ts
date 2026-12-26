import { handleError } from '@typeport/handle-error';

import type { AttemptCompletion } from '../index.js';

export class ScheduledCompletion<T> implements AttemptCompletion<T> {
  #onComplete: ((outcome: T) => void) | undefined;
  #schedule: ((task: () => void) => void) | undefined;

  constructor(onComplete: (outcome: T) => void, schedule: (task: () => void) => void) {
    this.#onComplete = onComplete;
    this.#schedule = schedule;
  }

  get isCurrent(): boolean {
    return this.#schedule !== undefined;
  }

  complete(outcome: T): void {
    const schedule = this.#schedule;

    if (schedule === undefined) return;
    this.#schedule = undefined;

    const run = (): void => this.#run(outcome);

    try {
      schedule(run);
    } catch (error) {
      handleError(error, this);
      // The attempt would otherwise block every later Open.
      run();
    }
  }

  revoke(): void {
    this.#onComplete = undefined;
    this.#schedule = undefined;
  }

  #run(outcome: T): void {
    const onComplete = this.#onComplete;

    if (onComplete === undefined) return;
    this.#onComplete = undefined;
    onComplete(outcome);
  }
}
