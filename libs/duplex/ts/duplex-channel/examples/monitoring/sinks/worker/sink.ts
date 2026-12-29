import { extname } from 'node:path';
import { Worker } from 'node:worker_threads';

import type { DetachedBatch } from '../../batch/index.js';
import { BoundedExportSink } from '../bounded.js';
import type { NodeWorkerSinkOptions } from './options.js';
import type { WorkerRequest } from './request.js';
import type { WorkerResponse } from './response.js';

/** Processes batches on a Node worker thread, which acknowledges each one before its slot is granted again. */
export class NodeWorkerExportSink extends BoundedExportSink {
  readonly #worker: Worker;
  readonly #options: NodeWorkerSinkOptions;
  #isClosed = false;

  constructor(options: NodeWorkerSinkOptions = {}) {
    super(options);
    this.#options = options;
    this.#worker = new Worker(new URL(`./entry${extname(import.meta.url)}`, import.meta.url));
    this.#worker.unref();
    this.#worker.on('message', (response: WorkerResponse) => this.#handleResponse(response));
    this.#worker.on('error', () => this.#handleWorkerEnd());
    this.#worker.on('exit', () => this.#handleWorkerEnd());
  }

  /** Kills the worker immediately to exercise failure handling during an active batch. */
  async terminateNow(): Promise<void> {
    await this.#worker.terminate();
  }

  /** The structured clone copies a bounded group of scalars. Formatting happens on the worker. */
  protected submitBatch(slotId: number, batch: DetachedBatch): void {
    const request: WorkerRequest = {
      slotId,
      batch,
      includeResult: this.#options.onAfterProcess !== undefined,
      simulateDelayMs: this.#options.simulateDelayMs ?? 0,
      simulateFailure: this.#options.simulateFailure ?? false
    };

    try {
      this.#worker.postMessage(request);
    } catch {
      this.failBatch(slotId);
    }
  }

  protected continueExport(): void {}

  /** Never waits for the termination: a worker blocked in a native call would outlast the deadline. */
  protected close(): void {
    this.#isClosed = true;
    void this.#worker.terminate();
  }

  #handleResponse({ slotId, ok, processed: result }: WorkerResponse): void {
    if (!ok) {
      this.failBatch(slotId);

      return;
    }

    this.completeBatch(slotId, () => {
      if (result === undefined) return;
      this.#options.onAfterProcess?.(result);
    });
  }

  #handleWorkerEnd(): void {
    if (this.isFailed || this.#isClosed) return;
    this.failAll();
  }
}
