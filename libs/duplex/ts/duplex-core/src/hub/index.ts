import { Emitter } from '@typeport/emitter';

import { Fifo } from '../channel/streams/fifo.js';
import { CLOCK_READ_INTERVAL, CYCLE_TIME_LIMIT_MS, CYCLE_ITEM_LIMIT, TURN_ITEM_LIMIT } from '../const.js';

export interface Schedulable {
  processTurn(limit: number): number;
  readonly hasMore: boolean;
  defer(task: () => void): void;
  scheduleNextTurn(task: () => void): void;
  getTime(): number;
}

export class Hub {
  static readonly current = new Hub();

  readonly #pendingTransports = new Fifo<Schedulable>();
  #afterEventEmitter = new Emitter<() => void>();
  readonly #cycleTask = (): void => {
    this.#hasPendingCycle = false;
    this.#runCycle();
  };

  #queuedCount = 0;
  #eventDepth = 0;
  #isActive = false;
  #hasPendingCycle = false;

  private constructor() {}

  get queuedCount(): number {
    return this.#queuedCount;
  }

  handleEnqueue(transport: Schedulable, joinsQueue: boolean): void {
    this.#queuedCount++;
    if (joinsQueue) this.#pendingTransports.push(transport);
    if (this.#eventDepth !== 0) return;
    this.#schedule(transport.defer.bind(transport));
  }

  dropQueuedWork(count: number): void {
    this.#queuedCount = Math.max(this.#queuedCount - count, 0);
  }

  processAfterBatch(transport: Schedulable): void {
    if (this.#isActive || this.#queuedCount === 0) return;
    if (this.#queuedCount <= CYCLE_ITEM_LIMIT) this.#runCycle();
    else this.#schedule(transport.defer.bind(transport));
  }

  get inEvent(): boolean {
    return this.#eventDepth > 0;
  }

  scheduleAfterEvent(task: () => void): void {
    this.#afterEventEmitter.emitter.add(task);
  }

  beginEvent(): void {
    this.#eventDepth++;
  }

  endEvent(): void {
    if (--this.#eventDepth !== 0) return;
    for (let tasks = this.#afterEventEmitter; tasks.emitter.isActive; tasks = this.#afterEventEmitter) {
      this.#afterEventEmitter = new Emitter();
      tasks.emit();
    }

    const front = this.#pendingTransports.peek();

    if (this.#isActive || this.#queuedCount <= 0 || front === undefined) return;
    this.#schedule(front.defer.bind(front));
  }

  #schedule(defer: (task: () => void) => void): void {
    if (this.#hasPendingCycle) return;
    this.#hasPendingCycle = true;
    defer(this.#cycleTask);
  }

  #runCycle(): void {
    if (this.#isActive) return;
    this.#isActive = true;
    this.beginEvent();

    const transports = this.#pendingTransports;
    let startTime: number | undefined;
    let completedWork = 0;
    let lastTransport: Schedulable | undefined;

    try {
      for (let transport = transports.shift(); transport !== undefined; transport = transports.shift()) {
        lastTransport = transport;
        startTime ??= transport.getTime();

        const processedCount = transport.processTurn(Math.min(TURN_ITEM_LIMIT, CYCLE_ITEM_LIMIT - completedWork));

        this.#queuedCount -= processedCount;
        if (transport.hasMore) transports.push(transport);

        const workBefore = completedWork;

        completedWork += processedCount;
        if (
          completedWork >= CYCLE_ITEM_LIMIT ||
          (Math.floor(completedWork / CLOCK_READ_INTERVAL) > Math.floor(workBefore / CLOCK_READ_INTERVAL) &&
            transport.getTime() - startTime >= CYCLE_TIME_LIMIT_MS)
        )
          break;
      }
    } finally {
      this.#isActive = false;

      const front = transports.peek() ?? lastTransport;

      if (this.#queuedCount > 0 && front !== undefined && !this.#hasPendingCycle) {
        this.#hasPendingCycle = true;
        front.scheduleNextTurn(this.#cycleTask);
      }

      this.endEvent();
    }
  }
}
