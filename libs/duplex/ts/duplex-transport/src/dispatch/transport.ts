import { EndpointDispatch } from './endpoint.js';
import type { FragmentMark } from './order/mark.js';
import type { Work, WorkQueue } from './queue.js';

/** Orders the work of all channels of a transport. */
export class TransportDispatch {
  readonly #queue: WorkQueue;
  readonly #capacity: { refreshCapacity(): void };

  constructor(queue: WorkQueue, capacity: { refreshCapacity(): void }) {
    this.#queue = queue;
    this.#capacity = capacity;
  }

  get hasQueuedWork(): boolean {
    return this.#queue.hasWork;
  }

  get readyCount(): number {
    return this.#queue.readyCount;
  }

  register(): EndpointDispatch {
    return new EndpointDispatch(this.#queue, this);
  }

  /** Inserts the work at the mark, or after all other work without one. */
  enqueue(work: Work, mark?: FragmentMark): void {
    this.#queue.enqueue(work, mark);
  }

  resumeDispatch(): void {
    this.#queue.resumeDispatch();
    this.#capacity.refreshCapacity();
  }

  reserveMark(): FragmentMark {
    return this.#queue.reserveMark();
  }

  releaseMark(mark: FragmentMark): void {
    this.#queue.releaseMark(mark);
  }

  clear(): void {
    this.#queue.clear();
  }
}
