import type { DetachedBatch } from '../batch/index.js';
import { Deadline } from '../deadline.js';
import type { ExportSlotGrant } from './grant.js';
import type { ExportSink } from './sink.js';
import type { SlotOptions } from './slots/options.js';
import { SlotPool } from './slots/pool.js';
import type { ExportSinkStatistics } from './statistics.js';

const DRAIN_STEP_MS = 1;

/** Accounts for every batch once: as completed, or as discarded after a failure or the deadline. */
export abstract class BoundedExportSink implements ExportSink {
  readonly #slots: SlotPool;
  readonly #submittedSlots = new Set<number>();
  #completedBatches = 0;
  #exportFailures = 0;
  #discardedBatches = 0;
  #isFailed = false;
  #isStopping = false;
  #shutdown: Promise<void> | undefined;

  constructor(options: SlotOptions) {
    this.#slots = new SlotPool(options);
  }

  get isFailed(): boolean {
    return this.#isFailed;
  }

  get isAvailable(): boolean {
    return !this.#isFailed && !this.#isStopping;
  }

  registerOwner(intervalMs: number, previousOwnerId?: number): number | undefined {
    return this.isAvailable ? this.#slots.registerOwner(intervalMs, previousOwnerId) : undefined;
  }

  unregisterOwner(ownerId: number): void {
    this.#slots.unregisterOwner(ownerId);
  }

  tryReserveSlot(ownerId: number, isFinal = false): ExportSlotGrant | undefined {
    const slotId = this.isAvailable ? this.#slots.tryReserve(ownerId, isFinal) : undefined;

    if (slotId === undefined) return undefined;

    let isSettled = false;

    return {
      commit: (batch) => {
        if (isSettled) return;
        isSettled = true;
        this.#acceptBatch(slotId, batch);
      },
      release: () => {
        if (isSettled) return;
        isSettled = true;
        this.#slots.release(slotId);
      }
    };
  }

  getStatistics(): ExportSinkStatistics {
    return {
      inFlightSlots: this.#slots.reservedCount,
      maxSlots: this.#slots.maxSlots,
      completedBatches: this.#completedBatches,
      exportFailures: this.#exportFailures,
      discardedBatches: this.#discardedBatches,
      isFailed: this.#isFailed
    };
  }

  /** Lets submitted batches finish until the deadline and discards the others. */
  stop(deadlineMs = 100): Promise<void> {
    this.#shutdown ??= this.#stopWithin(new Deadline(deadlineMs));

    return this.#shutdown;
  }

  /** Settle the slot with `completeBatch` or `failBatch`, now or later. */
  protected abstract submitBatch(slotId: number, batch: DetachedBatch): void;

  /** Runs once per turn while the sink stops. */
  protected abstract continueExport(): void;

  protected abstract close(): void;

  /** Ignores a slot that was already discarded. An exception from `emit` fails only this batch. */
  protected completeBatch(slotId: number, emit: () => void): void {
    if (!this.#submittedSlots.has(slotId)) return;
    try {
      emit();
    } catch {
      this.failBatch(slotId);

      return;
    }

    if (!this.#settleSlot(slotId)) return;
    this.#completedBatches++;
  }

  protected failBatch(slotId: number): void {
    if (!this.#settleSlot(slotId)) return;
    this.#exportFailures++;
    this.#discardedBatches++;
  }

  protected failAll(): void {
    this.#isFailed = true;
    this.#exportFailures += this.#submittedSlots.size;
    this.#discardSubmitted();
  }

  async #stopWithin(deadline: Deadline): Promise<void> {
    this.#isStopping = true;
    while (this.#submittedSlots.size > 0 && !deadline.isExpired) {
      this.continueExport();
      if (this.#submittedSlots.size === 0) break;
      await deadline.wait(DRAIN_STEP_MS);
    }

    this.#discardSubmitted();
    this.close();
  }

  #acceptBatch(slotId: number, batch: DetachedBatch): void {
    if (!this.isAvailable) {
      this.#discardedBatches++;
      this.#slots.release(slotId);

      return;
    }

    this.#submittedSlots.add(slotId);
    this.submitBatch(slotId, batch);
  }

  #settleSlot(slotId: number): boolean {
    if (!this.#submittedSlots.delete(slotId)) return false;
    this.#slots.release(slotId);

    return true;
  }

  #discardSubmitted(): void {
    this.#discardedBatches += this.#submittedSlots.size;
    this.#submittedSlots.clear();
    this.#slots.releaseAll();
  }
}
