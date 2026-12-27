import type { DetachedBatch } from '../../batch/index.js';
import type { ProcessedBatch } from '../../processing/result.js';
import type { SlotOptions } from '../slots/options.js';

export interface CooperativeSinkOptions extends SlotOptions {
  /** Runs on the owner and must not block: a deadline can only take effect between two batches. */
  readonly emit?: (result: ProcessedBatch, batch: DetachedBatch) => void;
}
