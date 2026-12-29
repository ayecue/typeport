import { OutboxGrant, type OrderedQueues, type OrderedStrategy } from '@typeport/duplex-strategy';

import { BundlePass } from './pass.js';

export const MAX_BATCH_BYTES = 64 * 1024;
export const MIN_FRAGMENT_BYTES = 16 * 1024;

/**
 * Default ordered strategy: groups frames by bundle, shares a 64 KiB batch budget across
 * ready channels, and fragments frames larger than a channel's share (at least 16 KiB).
 */
export class BatchStrategy implements OrderedStrategy {
  readonly targetBytes: number;
  readonly #minFragmentBytes: number;
  readonly #pass = new BundlePass();
  #active: number[] | undefined;

  constructor(targetBytes = MAX_BATCH_BYTES, minFragmentBytes = MIN_FRAGMENT_BYTES) {
    this.targetBytes = Math.max(1, Math.floor(targetBytes));
    this.#minFragmentBytes = Math.min(this.targetBytes, Math.max(1, Math.floor(minFragmentBytes)));
  }

  getFlushThreshold(pendingBytes: number): number {
    return pendingBytes >= this.targetBytes ? pendingBytes + this.targetBytes : this.targetBytes;
  }

  begin(ready: readonly number[], queues: OrderedQueues): void {
    this.#pass.start(ready, queues);
  }

  plan(queues: OrderedQueues, grants: OutboxGrant[]): boolean {
    grants.length = 0;

    const group = this.#pass.nextGroup(queues);

    if (group === undefined) return false;
    if (group.kind === 'single') {
      grants.push(
        OutboxGrant.budget(group.outbox, group.bundle, this.targetBytes, this.targetBytes, this.#minFragmentBytes)
      );

      return true;
    }

    const share = Math.max(1, Math.floor(this.targetBytes / group.outboxes.length));
    const fragmentSize = Math.max(share, this.#minFragmentBytes);

    for (let index = 0; index < group.outboxes.length; index++) {
      grants.push(
        OutboxGrant.budget(group.outboxes[index]!, group.bundle, share, fragmentSize, this.#minFragmentBytes)
      );
    }

    this.#active = group.outboxes;

    return true;
  }

  exclude(outbox: number): void {
    this.#pass.exclude(outbox);
  }

  commit(queues: OrderedQueues): void {
    const group = this.#active;

    if (group === undefined) return;
    this.#active = undefined;
    this.#pass.advance(queues, group);
  }

  reset(): void {
    this.#pass.reset();
    this.#active = undefined;
  }
}
