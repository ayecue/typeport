import type { DeliverySubmission } from './submission.js';

export enum Selection {
  Accepted,
  Blocked,
  Full
}

export interface DeliveryStrategy<Options = unknown, Stats = unknown> {
  readonly deadline: number;
  readonly isReady: boolean;
  getStats(): Stats;
  bind(binding: symbol, options: Options): number;
  /** Transport advances due strategies through submission.now and releases discarded bytes first. An expired key starts a new slot. */
  submit(submission: DeliverySubmission): void;
  advance(now: number, discard: (handle: symbol) => void): void;
  flush(binding: symbol): void;
  invalidate(binding: symbol, key: number): symbol | undefined;
  select(include: (handle: symbol) => Selection): void;
  release(binding: symbol): void;
}

export type StrategyType<Options = unknown, Stats = unknown> = abstract new (
  ...args: never[]
) => DeliveryStrategy<Options, Stats>;
