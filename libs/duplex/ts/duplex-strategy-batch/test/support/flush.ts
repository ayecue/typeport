import type { OutboxGrant } from '@typeport/duplex-strategy';
import { BatchStrategy } from '../../src/index.js';
import { MetadataOutbox, QueueSet } from './outbox.js';

export class Flush {
  readonly strategy = new BatchStrategy();
  readonly grants: OutboxGrant[] = [];

  constructor(readonly outboxes: MetadataOutbox[]) {}

  begin(): void {
    const ready: number[] = [];

    this.outboxes.forEach((outbox, index) => {
      if (outbox.isEmpty) return;
      ready.push(index);
    });
    this.beginWith(ready);
  }

  beginWith(ready: readonly number[]): void {
    this.strategy.begin(ready, new QueueSet(this.outboxes));
  }

  commitNext(): Array<readonly [number, number, number]> | undefined {
    const queues = new QueueSet(this.outboxes);

    if (!this.strategy.plan(queues, this.grants)) return undefined;

    const committed = this.grants.map(
      (grant) => [grant.outbox, grant.bundle, this.outboxes[grant.outbox]!.consumeBundle(grant.bundle)] as const
    );

    this.strategy.commit(queues);

    return committed;
  }

  commitRoute(index: number): readonly [number, number, number] | undefined {
    this.strategy.exclude(index);

    const bundle = this.outboxes[index]?.frontBundle;

    if (bundle === undefined) return undefined;

    return [index, bundle, this.outboxes[index]!.consumeBundle(bundle)] as const;
  }
}
