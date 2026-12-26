import type { ProcessedBatch } from '../../processing/processed.js';

/** Acknowledges one batch. */
export interface WorkerResponse {
  readonly slotId: number;
  readonly ok: boolean;
  readonly processed?: ProcessedBatch;
}
