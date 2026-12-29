import { MAX_BUFFERED_BYTES, type DeliveryStatus } from '@typeport/duplex-strategy';

import type { Driver } from '../../driver/contract.js';
import { ChannelError } from '../../errors/channel.js';
import type { Route } from '../../frame/route.js';
import { Deadline } from '../../scheduler/deadline.js';
import type { Scheduler } from '../../scheduler/contract.js';
import type { WriteCapacity } from '../capacity/state.js';
import type { Drain } from '../drain.js';
import type { FlushSchedule } from '../flush.js';
import { DeliveryRegistry } from './registry.js';

export class DeliverySchedule {
  readonly registry = new DeliveryRegistry();
  readonly #driver: Driver;
  readonly #scheduler: Scheduler;
  readonly #capacity: WriteCapacity;
  readonly #drain: Drain;
  readonly #flush: FlushSchedule;
  readonly #canFlush: () => boolean;
  readonly #deadline: Deadline;
  readonly #retry = (): void => this.#handleDeadline();
  #scheduleDepth = 0;
  #isClosed = false;
  #revision = 0;

  constructor(
    driver: Driver,
    scheduler: Scheduler,
    capacity: WriteCapacity,
    drain: Drain,
    flush: FlushSchedule,
    canFlush: () => boolean
  ) {
    this.#driver = driver;
    this.#scheduler = scheduler;
    this.#capacity = capacity;
    this.#drain = drain;
    this.#flush = flush;
    this.#canFlush = canFlush;
    this.#deadline = new Deadline(scheduler, this.#retry);
  }

  getLimit(route: Route, type: number, key: number): number {
    const limit = this.registry.getLimit(route, type, key);
    const outputBytes = this.#capacity.outputBytes;

    if (Math.max(1, outputBytes) + this.registry.pendingBytes + limit <= MAX_BUFFERED_BYTES) return limit;

    // At capacity, expiry may release space before a new submission needs the codec.
    if (this.registry.getDeadline() <= this.#scheduler.getTime()) {
      const before = this.registry.pendingBytes;

      this.advance();
      this.schedule();
      if (before > this.registry.pendingBytes) this.#handleRelease();

      return this.registry.getLimit(route, type, key, this.#capacity.outputBytes);
    }

    return this.registry.getLimit(route, type, key, outputBytes);
  }

  submit(route: Route, type: number, key: number, frame: Uint8Array): DeliveryStatus {
    const binding = this.registry.getBindingId(route, type);
    const { pendingBytes, isReady } = this.registry;
    const getOutputBytes = (): number => {
      if (this.#isClosed) throw ChannelError.createUnavailable();

      return this.#capacity.outputBytes;
    };

    try {
      const now = this.#scheduler.getTime();

      if (this.registry.getBindingId(route, type) !== binding) throw ChannelError.createUnavailable();

      return this.registry.submit(route, type, key, frame, now, getOutputBytes);
    } finally {
      this.schedule();
      if (pendingBytes > this.registry.pendingBytes || (isReady && !this.registry.isReady)) this.#handleRelease();
    }
  }

  invalidate(route: Route, type: number, key: number): boolean {
    if (!this.registry.invalidate(route, type, key)) return false;
    this.schedule();
    this.#handleRelease();

    return true;
  }

  flush(route: Route): void {
    this.registry.flush(route);
    this.schedule();
  }

  release(route: Route): void {
    this.registry.release(route);
    this.schedule();
    this.#handleRelease();
  }

  advance(isDeferred = false): void {
    try {
      this.registry.advance(this.#scheduler.getTime(), isDeferred);
    } catch (error) {
      this.schedule();
      throw error;
    }
  }

  schedule(allowFlush = true): void {
    // Whoever advances the strategies schedules once all of them have finished.
    if (this.#isClosed || this.registry.isAdvancing) return;

    const revision = ++this.#revision;
    const deadline = this.registry.getDeadline();
    const ready = this.registry.isReady && this.#canFlush();
    const needsCapacity =
      ready && (!this.#driver.isWritable || this.#capacity.observeDriverBytes() >= MAX_BUFFERED_BYTES);
    const now = this.#scheduler.getTime();

    // Driver and strategy callbacks can close the transport or change the next deadline.
    if (revision !== this.#revision) return;
    this.#scheduleDepth++;
    try {
      this.#capacity.setDeliveryRetry(needsCapacity ? this.#retry : undefined);
      if (revision !== this.#revision) return;
      this.#deadline.schedule(deadline, Math.ceil(deadline - now));
    } finally {
      this.#scheduleDepth--;
    }

    if (revision !== this.#revision || !ready || needsCapacity || !allowFlush) return;
    this.#flush.schedule();
  }

  close(): void {
    this.#isClosed = true;
    this.#revision++;
    this.#deadline.clear();
  }

  #handleDeadline(): void {
    this.advance(this.#scheduleDepth === 0);
    this.schedule();
    this.#drain.check();
    this.#capacity.resume();
  }

  #handleRelease(): void {
    this.#drain.check();
    if (!this.#capacity.isRequested) return;
    this.#capacity.scheduleResume();
  }
}
