import type { DetachedBatch } from '../../batch/index.js';
import type { ProcessedBatch } from '../../processing/processed.js';
import { BatchProcessor } from '../../processing/processor.js';
import { BoundedExportSink } from '../bounded.js';
import type { CooperativeSinkOptions } from './options.js';

/** Processes batches on the owner's event loop, for hosts without a worker. */
export class CooperativeExportSink extends BoundedExportSink {
  readonly #emit: (processed: ProcessedBatch, batch: DetachedBatch) => void;
  readonly #processor = new BatchProcessor();
  readonly #queue: { readonly slotId: number; readonly batch: DetachedBatch }[] = [];
  #isPaused = false;

  constructor(options: CooperativeSinkOptions = {}) {
    super(options);
    this.#emit = options.emit ?? (() => {});
  }

  pause(): void {
    this.#isPaused = true;
  }

  resume(): void {
    this.#isPaused = false;
    this.processQueued();
  }

  failSink(): void {
    this.failAll();
    this.close();
  }

  /** Once the sink stops, its turns process the queue instead, so that the deadline applies. */
  processQueued(): void {
    while (this.isAvailable && this.#queue.length > 0 && !this.#isPaused) this.continueExport();
  }

  protected submitBatch(slotId: number, batch: DetachedBatch): void {
    this.#queue.push({ slotId, batch });
    this.processQueued();
  }

  protected continueExport(): void {
    const next = this.#isPaused ? undefined : this.#queue.shift();

    if (next === undefined) return;
    this.completeBatch(next.slotId, () => this.#emit(this.#processor.processBatch(next.batch), next.batch));
  }

  protected close(): void {
    this.#queue.length = 0;
  }
}
