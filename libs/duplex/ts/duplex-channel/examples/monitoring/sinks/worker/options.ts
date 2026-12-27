import type { ProcessedBatch } from '../../processing/result.js';
import type { SlotOptions } from '../slots/options.js';

export interface NodeWorkerSinkOptions extends SlotOptions {
  /** Runs on the owner. Without it the worker returns only an acknowledgement. */
  readonly onAfterProcess?: (result: ProcessedBatch) => void;
  readonly simulateDelayMs?: number;
  readonly simulateFailure?: boolean;
}
