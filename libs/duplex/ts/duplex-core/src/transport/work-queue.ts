import { Fifo } from '../channel/streams/fifo.js';
import { PAUSE_THRESHOLD, RESUME_THRESHOLD } from '../const.js';
import type { Driver } from '../driver/index.js';
import type { Hub, Schedulable } from '../hub/index.js';

export interface Work {
  proceed(): void;
}

class FragmentMark {
  constructor(readonly owner: object) {}
}

export class WorkQueue implements Schedulable {
  readonly #driver: Driver;
  readonly #hub: Hub;
  readonly #queue = new Fifo<Work>();
  readonly #backlog: (Work | FragmentMark)[] = [];
  #activeFragmentMark: FragmentMark | undefined;
  #hasPendingTurn = false;
  #inPause = false;

  constructor(driver: Driver, hub: Hub) {
    this.#driver = driver;
    this.#hub = hub;
  }

  enqueue(work: Work): void {
    const backlog = this.#backlog;

    if (backlog.length === 0) return this.#push(work);

    if (this.#activeFragmentMark === undefined) backlog.push(work);
    else backlog.splice(backlog.indexOf(this.#activeFragmentMark), 0, work);
  }

  #push(work: Work): void {
    const queue = this.#queue;

    queue.push(work);
    if (queue.size > PAUSE_THRESHOLD && !this.#inPause) {
      this.#inPause = true;
      this.#driver.pause();
    }

    const joinsQueue = !this.#hasPendingTurn;

    this.#hasPendingTurn = true;
    this.#hub.handleEnqueue(this, joinsQueue);
  }

  addFragmentMark(owner: object): void {
    this.#backlog.push(new FragmentMark(owner));
  }

  fillFragmentMark(owner: object): void {
    this.#activeFragmentMark = this.#backlog.find(
      (entry): entry is FragmentMark => entry instanceof FragmentMark && entry.owner === owner
    );
  }

  removeFragmentMark(owner: object): void {
    const backlog = this.#backlog;
    const index = backlog.findIndex((entry) => entry instanceof FragmentMark && entry.owner === owner);

    if (index === -1) return;
    if (this.#activeFragmentMark?.owner === owner) this.#activeFragmentMark = undefined;
    backlog.splice(index, 1);

    const count = backlog.findIndex((entry) => entry instanceof FragmentMark);

    for (const work of backlog.splice(0, count === -1 ? backlog.length : count)) this.#push(work as Work);
  }

  clear(): void {
    this.#activeFragmentMark = undefined;
    this.#backlog.length = 0;
    this.#hub.dropQueuedWork(this.#queue.drain().length);
  }

  get hasMore(): boolean {
    return this.#hasPendingTurn;
  }

  get hasWork(): boolean {
    return this.#queue.size > 0 || this.#backlog.length > 0;
  }

  processTurn(limit: number, clock: Schedulable, deadline: number): number {
    const queue = this.#queue;
    let processedCount = 0;

    while (processedCount < limit && queue.size > 0) {
      if (processedCount > 0 && clock.getTime() >= deadline) break;
      queue.shift()!.proceed();
      processedCount++;
    }

    if (this.#inPause && queue.size < RESUME_THRESHOLD) {
      this.#inPause = false;
      this.#driver.resume();
    }

    this.#hasPendingTurn = queue.size > 0;

    return processedCount;
  }

  defer(task: () => void): void {
    this.#driver.defer(task);
  }

  scheduleNextTurn(task: () => void): void {
    this.#driver.scheduleNextTurn(task);
  }

  getTime(): number {
    return this.#driver.getTime();
  }
}
