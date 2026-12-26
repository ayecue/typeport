import type { OrderedFrames } from './frames.js';
import type { PlannedSlice } from './slice.js';

export interface OrderedPlanner<R, T extends OrderedFrames<R>> {
  readonly slices: PlannedSlice<R, T>[];
  readonly targetBytes: number;
  getFlushThreshold(pending: number): number;
  planRoute(outbox: T): 'direct' | 'slices';
  canWriteDirectly(outbox: T): boolean;
  startPass(ready: readonly T[]): void;
  planNext(ready: readonly T[]): readonly T[] | undefined;
  advance(group: readonly T[]): void;
  endPass(): void;
}
