import { Fifo } from '../fifo.js';
import type { Schedulable } from '../hub/cycle.js';
import type { Hub } from '../hub/runtime.js';
import type { Scheduler } from '../scheduler/contract.js';
import { WorkEntry, type WorkOwner } from './order/entry.js';
import { FragmentOrder } from './order/fragments.js';
import type { FragmentMark } from './order/mark.js';
import { ReadPressure, type ReadControl } from './pressure.js';

export interface Work {
  prepareDispatch?(readsPaused: boolean): boolean;
  proceed(): void;
}

export class WorkQueue implements Schedulable {
  readonly #requestCapacity: () => void;
  readonly #scheduler: Scheduler;
  readonly #hub: Hub;
  readonly #queue = new Fifo<WorkEntry>();
  readonly #fragmentOrder = new FragmentOrder();
  readonly #pressure: ReadPressure;
  #hasPendingTurn = false;
  #waitingForCapacity = false;

  constructor(scheduler: Scheduler, hub: Hub, reads: ReadControl, requestCapacity: () => void = () => {}) {
    this.#requestCapacity = requestCapacity;
    this.#scheduler = scheduler;
    this.#hub = hub;
    this.#pressure = new ReadPressure(reads);
  }

  get hasMore(): boolean {
    return this.#hasPendingTurn;
  }

  get needsCapacity(): boolean {
    return this.#waitingForCapacity;
  }

  get hasWork(): boolean {
    return this.#queue.size > 0 || !this.#fragmentOrder.isEmpty;
  }

  get readyCount(): number {
    return this.#queue.size;
  }

  isBlockedBy(owner: WorkOwner): boolean {
    return this.#waitingForCapacity && this.#queue.peek()?.owner === owner;
  }

  enqueue(work: Work, mark?: FragmentMark, owner?: WorkOwner): void {
    const entry = new WorkEntry(work, owner);

    if (this.#fragmentOrder.isEmpty) this.#push(entry);
    else this.#fragmentOrder.insert(entry, mark);
  }

  reserveMark(owner?: WorkOwner): FragmentMark {
    return this.#fragmentOrder.reserve(owner);
  }

  releaseMark(mark: FragmentMark, owner?: WorkOwner): void {
    for (const entry of this.#fragmentOrder.release(mark, owner)) this.#push(entry);
  }

  releaseMarks(owner: WorkOwner): void {
    for (const entry of this.#fragmentOrder.releaseAll(owner)) this.#push(entry);
  }

  clear(): void {
    this.#waitingForCapacity = false;
    this.#fragmentOrder.clear();
    this.#hub.dropQueuedWork(this.#queue.drain().length);
  }

  resumeDispatch(): void {
    if (!this.#waitingForCapacity) return;
    this.#waitingForCapacity = false;
    // A synchronous capacity notification can arrive before the current turn ends.
    if (this.#hasPendingTurn) return;
    this.#hasPendingTurn = true;
    this.#hub.requeue(this);
  }

  processTurn(limit: number, clock: Schedulable, deadline: number): number {
    const queue = this.#queue;
    const pressure = this.#pressure;
    let processedCount = 0;

    try {
      while (processedCount < limit && queue.size > 0) {
        if (processedCount > 0 && clock.getTime() >= deadline) break;

        const entry = queue.peek()!;
        const { work } = entry;
        const ready = entry.isRevoked ? undefined : work.prepareDispatch?.(pressure.isPaused);

        // Preparing a response can synchronously close the transport and clear its queue.
        if (ready !== undefined && queue.peek() !== entry) break;
        // Preparing a response can also revoke the endpoint, whose work then no longer needs capacity.
        if (ready === false && !entry.isRevoked) {
          this.#waitingForCapacity = true;
          this.#requestCapacity();
          break;
        }

        queue.shift();
        processedCount++;
        if (!entry.isRevoked) work.proceed();
        if (pressure.canResume(queue.size)) break;
      }

      pressure.tryResume(queue.size);
    } catch (error) {
      // The cycle cannot subtract the count if the turn throws before returning it.
      this.#hub.dropQueuedWork(processedCount);
      throw error;
    } finally {
      this.#hasPendingTurn = queue.size > 0 && !this.#waitingForCapacity;
    }

    return processedCount;
  }

  defer(task: () => void): void {
    this.#scheduler.defer(task);
  }

  scheduleNextTurn(task: () => void): void {
    this.#scheduler.scheduleNextTurn(task);
  }

  getTime(): number {
    return this.#scheduler.getTime();
  }

  #push(entry: WorkEntry): void {
    this.#queue.push(entry);

    const needsScheduling = !this.#hasPendingTurn && !this.#waitingForCapacity;

    if (needsScheduling) this.#hasPendingTurn = true;
    this.#hub.handleEnqueue(this, needsScheduling);
    if (!this.#pressure.tryPause(this.#queue.size)) return;
    this.resumeDispatch();
  }
}
