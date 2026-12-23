import { handleError } from '@typeport/handle-error';

import { Fifo } from '../channel/streams/fifo.js';
import { CYCLE_TIME_LIMIT_MS, CYCLE_ITEM_LIMIT, TURN_ITEM_LIMIT } from '../const.js';

export interface Schedulable {
  processTurn(limit: number, clock: Schedulable, deadline: number): number;
  readonly hasMore: boolean;
  defer(task: () => void): void;
  scheduleNextTurn(task: () => void): void;
  getTime(): number;
}

export class Hub {
  static readonly current = new Hub();

  readonly #pendingTransports = new Fifo<Schedulable>();
  #afterEventTasks: (() => void) | (() => void)[] | undefined;
  readonly #cycleTask = (): void => {
    this.#pendingCycle = undefined;
    this.#runCycle();
  };

  readonly #deferredTask = (): void => {
    // An intervening read can run the cycle inline and exhaust its budget.
    if (this.#pendingCycle !== 'deferred') return;
    this.#cycleTask();
  };

  #queuedCount = 0;
  #eventDepth = 0;
  #isActive = false;
  #pendingCycle: 'deferred' | 'nextTurn' | undefined;

  private constructor() {}

  get queuedCount(): number {
    return this.#queuedCount;
  }

  handleEnqueue(transport: Schedulable, joinsQueue: boolean): void {
    this.#queuedCount++;
    if (joinsQueue) this.#pendingTransports.push(transport);
    if (this.#eventDepth !== 0) return;
    this.#schedule(transport);
  }

  dropQueuedWork(count: number): void {
    this.#queuedCount = Math.max(this.#queuedCount - count, 0);
  }

  processAfterBatch(transport: Schedulable): void {
    if (this.#isActive || this.#pendingCycle === 'nextTurn' || this.#queuedCount === 0) return;
    if (this.#queuedCount <= CYCLE_ITEM_LIMIT) this.#runCycle();
    else this.#schedule(transport);
  }

  get inEvent(): boolean {
    return this.#eventDepth > 0;
  }

  scheduleAfterEvent(task: () => void): void {
    const pending = this.#afterEventTasks;

    if (pending === undefined) this.#afterEventTasks = task;
    else if (typeof pending === 'function') this.#afterEventTasks = [pending, task];
    else pending.push(task);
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

    const front = this.#pendingTransports.peek();

    if (this.#isActive || this.#queuedCount <= 0 || front === undefined) return;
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
    if (this.#pendingCycle !== undefined) return;
    this.#pendingCycle = 'deferred';
    transport.defer(this.#deferredTask);
  }

  #runCycle(): void {
    if (this.#isActive) return;

    const transports = this.#pendingTransports;
    const clock = transports.peek();

    if (clock === undefined) return;
    this.#isActive = true;
    this.beginEvent();

    let completedWork = 0;

    try {
      // Drivers can have different time origins. Use one clock throughout a cycle.
      const deadline = clock.getTime() + CYCLE_TIME_LIMIT_MS;

      for (let transport = transports.shift(); transport !== undefined; transport = transports.shift()) {
        const limit = Math.min(TURN_ITEM_LIMIT, CYCLE_ITEM_LIMIT - completedWork);
        const processedCount = transport.processTurn(limit, clock, deadline);

        this.#queuedCount -= processedCount;
        if (transport.hasMore) transports.push(transport);
        completedWork += processedCount;
        if (completedWork >= CYCLE_ITEM_LIMIT || (transports.size > 0 && clock.getTime() >= deadline)) break;
      }
    } finally {
      this.#isActive = false;

      const front = transports.peek();

      if (this.#queuedCount > 0 && front !== undefined) {
        this.#pendingCycle = 'nextTurn';
        front.scheduleNextTurn(this.#cycleTask);
      }

      this.endEvent();
    }
  }
}
