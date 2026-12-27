import type { ExportSlotGrant } from './grant.js';
import type { ExportSinkStatistics } from './statistics.js';

export interface ExportSink {
  readonly isFailed: boolean;
  /** False once the sink has failed or begun to stop. */
  readonly isAvailable: boolean;
  /**
   * Returns the owner's identity, or undefined if every place is taken. An owner that returns passes its earlier
   * identity, which no other owner receives.
   */
  registerOwner(intervalMs: number, previousOwnerId?: number): number | undefined;
  /** Returns the owner's place and gives up its turn. A submitted batch retains its slot until it is settled. */
  unregisterOwner(ownerId: number): void;
  /** A stopping owner has a deadline, so its final batches go ahead of waiting owners. */
  tryReserveSlot(ownerId: number, isFinal?: boolean): ExportSlotGrant | undefined;
  getStatistics(): ExportSinkStatistics;
  stop(deadlineMs: number): Promise<void>;
}
