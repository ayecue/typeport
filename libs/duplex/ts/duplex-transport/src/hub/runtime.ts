import { handleError } from '@typeport/handle-error';

import { Cycle, CYCLE_ITEM_LIMIT, type Schedulable } from './cycle.js';

const NO_SUBMISSION = Symbol();
const NO_CALLBACK_ERROR = Symbol();

enum CycleKind {
  Deferred,
  NextTurn
}

export class Hub {
  static readonly current = new Hub();

  readonly #cycle = new Cycle();
  #afterEventTasks: (() => void) | (() => void)[] | undefined;
  readonly #cycleTask = (): void => {
    this.#revision++;
    this.#pendingCycle = undefined;
    this.#runCycle();
  };

  readonly #deferredTask = (): void => {
    // An intervening read can run the cycle inline and exhaust its budget.
    if (this.#pendingCycle !== CycleKind.Deferred) return;
    this.#cycleTask();
  };

  #eventDepth = 0;
  #pendingCycle: CycleKind | undefined;
  /** Changes when a cycle is scheduled or a scheduled cycle starts. */
  #revision = 0;
  #callbackError: unknown = NO_SUBMISSION;

  private constructor() {}

  get queuedCount(): number {
    return this.#cycle.queuedCount;
  }

  // Nested synchronous submissions restore the outer error marker. Never retain a thrown value between calls.
  beginSubmission(): unknown {
    const previous = this.#callbackError;

    this.#callbackError = NO_CALLBACK_ERROR;

    return previous;
  }

  endSubmission(previous: unknown): void {
    this.#callbackError = previous;
  }

  rethrowCallbackError(error: unknown): never {
    if (this.#callbackError !== NO_SUBMISSION) this.#callbackError = error;
    throw error;
  }

  isCallbackError(error: unknown): boolean {
    return Object.is(error, this.#callbackError);
  }

  handleEnqueue(transport: Schedulable, joinsQueue: boolean): void {
    this.#cycle.recordWork();
    if (joinsQueue) this.#cycle.add(transport);
    if (this.#eventDepth !== 0 || !transport.hasMore) return;
    this.#schedule(transport);
  }

  requeue(transport: Schedulable): void {
    this.#cycle.add(transport);
    this.#schedule(transport);
  }

  dropQueuedWork(count: number): void {
    this.#cycle.dropWork(count);
  }

  processAfterBatch(transport: Schedulable): void {
    const { isActive, queuedCount } = this.#cycle;

    if (isActive || this.#pendingCycle === CycleKind.NextTurn || queuedCount === 0) return;
    if (queuedCount <= CYCLE_ITEM_LIMIT) this.#runCycle();
    else this.#schedule(transport);
  }

  get inEvent(): boolean {
    return this.#eventDepth > 0;
  }

  scheduleAfterEvent(task: () => void): void {
    const afterEventTasks = this.#afterEventTasks;

    if (afterEventTasks === undefined) this.#afterEventTasks = task;
    else if (typeof afterEventTasks === 'function') this.#afterEventTasks = [afterEventTasks, task];
    else afterEventTasks.push(task);
  }

  beginEvent(): void {
    this.#eventDepth++;
  }

  endEvent(): void {
    if (--this.#eventDepth !== 0) return;
    for (let tasks = this.#afterEventTasks; tasks !== undefined; tasks = this.#afterEventTasks) {
      this.#afterEventTasks = undefined;
      if (typeof tasks === 'function') this.#runTask(tasks);
      else for (const task of tasks) this.#runTask(task);
    }

    const { front, isActive, queuedCount } = this.#cycle;

    if (isActive || queuedCount <= 0 || front === undefined) return;
    this.#schedule(front);
  }

  #runTask(task: () => void): void {
    try {
      task();
    } catch (error) {
      handleError(error, this);
    }
  }

  #schedule(transport: Schedulable): void {
    if (this.#pendingCycle !== undefined || this.#trySchedule(transport, CycleKind.Deferred)) return;

    // The other transports can have schedulers of their own, so their work doesn't have to wait for this one.
    for (const other of this.#cycle.listTransports()) {
      if (this.#pendingCycle !== undefined) return;
      if (other !== transport && this.#trySchedule(other, CycleKind.Deferred)) return;
    }
  }

  /** Returns false if the scheduler failed before the cycle started. A later error can come from the cycle. */
  #trySchedule(transport: Schedulable, kind: CycleKind): boolean {
    const previous = this.#pendingCycle;
    const revision = ++this.#revision;

    this.#pendingCycle = kind;
    try {
      if (kind === CycleKind.Deferred) transport.defer(this.#deferredTask);
      else transport.scheduleNextTurn(this.#cycleTask);

      return true;
    } catch (error) {
      if (this.#revision !== revision) throw error;
      this.#pendingCycle = previous;
      handleError(error, this);

      return false;
    }
  }

  #runCycle(): void {
    const cycle = this.#cycle;
    const clock = cycle.front;

    if (cycle.isActive || clock === undefined) return;
    this.beginEvent();
    try {
      cycle.run(clock);
    } finally {
      const { front } = cycle;

      try {
        // If this fails, the end of the event schedules the remaining work.
        if (cycle.queuedCount > 0 && front !== undefined) this.#trySchedule(front, CycleKind.NextTurn);
      } finally {
        this.endEvent();
      }
    }
  }
}
