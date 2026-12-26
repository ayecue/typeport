import type { ProcessedBatch } from '../../processing/processed.js';
import type { SlotOptions } from '../slots/options.js';

export interface NodeWorkerSinkOptions extends SlotOptions {
  /** Runs on the owner. Without it the worker returns only an acknowledgement. */
  readonly onProcessed?: (processed: ProcessedBatch) => void;
  readonly simulateDelayMs?: number;
  readonly simulateFailure?: boolean;
}
