import type { DetachedBatch } from '../batch/index.js';

/** One reserved batch slot. Only the first call has an effect. */
export interface ExportSlotGrant {
  commit(batch: DetachedBatch): void;
  release(): void;
}
