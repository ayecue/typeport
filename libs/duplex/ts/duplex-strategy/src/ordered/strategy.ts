import type { OutboxGrant } from './grant.js';
import type { OrderedQueues } from './queues.js';

/**
 * Scheduling policy for ordered transport output.
 *
 * An ordered strategy selects flush thresholds, route grouping, and per-route byte budgets.
 * The transport owns committed bytes and independently enforces ordering, fragmentation
 * continuity, and transport-wide capacity.
 */
export interface OrderedStrategy {
  readonly targetBytes: number;
  getFlushThreshold(pendingBytes: number): number;
  begin(ready: readonly number[], queues: OrderedQueues): void;
  plan(queues: OrderedQueues, grants: OutboxGrant[]): boolean;
  exclude(outbox: number): void;
  commit(queues: OrderedQueues): void;
  reset(): void;
}

export type OrderedStrategyFactory = () => OrderedStrategy;
