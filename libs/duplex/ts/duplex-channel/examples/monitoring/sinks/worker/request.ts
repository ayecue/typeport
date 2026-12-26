import type { DetachedBatch } from '../../batch/index.js';

export interface WorkerRequest {
  readonly slotId: number;
  readonly batch: DetachedBatch;
  readonly returnsProcessed: boolean;
  readonly simulateDelayMs: number;
  readonly simulateFailure: boolean;
}
