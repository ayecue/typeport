import type { WorkOwner } from './order/entry.js';
import type { FragmentMark } from './order/mark.js';
import type { Work, WorkQueue } from './queue.js';

/** Dispatches the work of one endpoint until its registration ends. */
export class EndpointDispatch implements WorkOwner {
  readonly #queue: WorkQueue;
  readonly #transport: { resumeDispatch(): void };
  #isRevoked = false;

  constructor(queue: WorkQueue, transport: { resumeDispatch(): void }) {
    this.#queue = queue;
    this.#transport = transport;
  }

  get isRevoked(): boolean {
    return this.#isRevoked;
  }

  /** Includes the work of other endpoints, because the transport dispatches all work in order. */
  get hasQueuedWork(): boolean {
    return !this.#isRevoked && this.#queue.hasWork;
  }

  /** Inserts the work at the endpoint's mark, or after all other work without one. */
  enqueue(work: Work, mark?: FragmentMark): void {
    if (this.#isRevoked) return;
    this.#queue.enqueue(work, mark, this);
  }

  resumeDispatch(): void {
    if (this.#isRevoked) return;
    this.#transport.resumeDispatch();
  }

  reserveMark(): FragmentMark | undefined {
    return this.#isRevoked ? undefined : this.#queue.reserveMark(this);
  }

  releaseMark(mark: FragmentMark): void {
    this.#queue.releaseMark(mark, this);
  }

  /** Queued work retains its place in the time and pressure limits, but no longer runs. */
  revoke(): void {
    if (this.#isRevoked) return;
    this.#isRevoked = true;
    this.#queue.releaseMarks(this);
    if (!this.#queue.isBlockedBy(this)) return;
    this.#transport.resumeDispatch();
  }
}
