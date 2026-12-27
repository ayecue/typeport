import { RoutePlan, type PlannedSlice } from '@typeport/duplex-strategy';
import { BatchPlanner } from '../../src/index.js';
import type { MetadataOutbox } from './outbox.js';

export const BATCH_BYTES = 64 * 1024;

export const MIN_FRAGMENT_BYTES = 16 * 1024;

export type SliceRange = readonly [outbox: string, start: number, end: number];

/** Plans and commits batches of the outboxes like a transport's writer. */
export class Flush {
  readonly planner = new BatchPlanner<string, MetadataOutbox>();
  readonly outboxes: MetadataOutbox[];
  #planned: readonly PlannedSlice<string, MetadataOutbox>[] = [];

  constructor(...outboxes: MetadataOutbox[]) {
    this.outboxes = outboxes;
  }

  get planned(): readonly PlannedSlice<string, MetadataOutbox>[] {
    return this.#planned;
  }

  start(ready = this.#getReady()): void {
    this.planner.startPass(ready);
  }

  commitNext(ready = this.#getReady()): readonly SliceRange[] | undefined {
    const group = this.planner.planNext(ready);

    if (group === undefined) return undefined;

    return this.#commit(group);
  }

  commitRoute(outbox: MetadataOutbox): readonly SliceRange[] {
    if (this.planner.planRoute(outbox) === RoutePlan.Direct) throw new Error('Expected planned slices');

    return this.#commit([]);
  }

  #getReady(): readonly MetadataOutbox[] {
    return this.outboxes.filter((outbox) => outbox.frontRun !== undefined);
  }

  #commit(group: readonly MetadataOutbox[]): readonly SliceRange[] {
    this.#planned = [...this.planner.slices];
    for (const slice of this.#planned) slice.outbox.commit(slice);
    this.planner.advance(group);

    return this.#planned.map(({ outbox, start, end }) => [outbox.name, start, end]);
  }
}
