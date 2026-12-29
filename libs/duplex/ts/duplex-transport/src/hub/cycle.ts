import { Fifo } from '../fifo.js';

export const CYCLE_ITEM_LIMIT = 1024;

const CYCLE_TIME_LIMIT_MS = 1;
const TURN_ITEM_LIMIT = 16;

export interface Schedulable {
  processTurn(limit: number, clock: Schedulable, deadline: number): number;
  readonly hasMore: boolean;
  defer(task: () => void): void;
  scheduleNextTurn(task: () => void): void;
  getTime(): number;
}

/** Shares a bounded amount of work and time among the transports with ready work. */
export class Cycle {
  readonly #transports = new Fifo<Schedulable>();
  #queuedCount = 0;
  #isActive = false;

  get queuedCount(): number {
    return this.#queuedCount;
  }

  get isActive(): boolean {
    return this.#isActive;
  }

  get front(): Schedulable | undefined {
    return this.#transports.peek();
  }

  listTransports(): Schedulable[] {
    return this.#transports.list();
  }

  add(transport: Schedulable): void {
    this.#transports.push(transport);
  }

  recordWork(): void {
    this.#queuedCount++;
  }

  dropWork(count: number): void {
    this.#queuedCount = Math.max(this.#queuedCount - count, 0);
  }

  run(clock: Schedulable): void {
    this.#isActive = true;
    try {
      // Drivers can have different time origins. Use one clock throughout a cycle.
      this.#runTurns(clock, clock.getTime() + CYCLE_TIME_LIMIT_MS);
    } finally {
      this.#isActive = false;
    }
  }

  #runTurns(clock: Schedulable, deadline: number): void {
    const transports = this.#transports;
    let completedWork = 0;

    for (let transport = transports.shift(); transport !== undefined; transport = transports.shift()) {
      const limit = Math.min(TURN_ITEM_LIMIT, CYCLE_ITEM_LIMIT - completedWork);

      try {
        const processedCount = transport.processTurn(limit, clock, deadline);

        this.#queuedCount -= processedCount;
        completedWork += processedCount;
      } finally {
        if (transport.hasMore) transports.push(transport);
      }

      if (completedWork >= CYCLE_ITEM_LIMIT || (transports.size > 0 && clock.getTime() >= deadline)) break;
    }
  }
}
