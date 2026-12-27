import type { ProcessedBatch } from '../../processing/result.js';

/** Acknowledges one batch. */
export interface WorkerResponse {
  readonly slotId: number;
  readonly ok: boolean;
  readonly processed?: ProcessedBatch;
}
