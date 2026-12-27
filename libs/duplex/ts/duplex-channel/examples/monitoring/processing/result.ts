import type { TransportRate } from './rate.js';

export interface ProcessedBatch {
  readonly ownerId: number;
  readonly sequence: number;
  readonly rates: readonly TransportRate[];
  readonly logLines: readonly string[];
}
