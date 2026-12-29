import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  type OrderedQueues,
  type OrderedStrategy,
  type OrderedStrategyFactory,
  OutboxGrant,
  Transport
} from '@typeport/duplex-transport';
import type { IncomingStream, NextHandler, ResponseWriter } from '../../src/index.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Phase } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  ObserverChannel,
  ObserverRouter,
  type Status as ClientStatus
} from '@typeport/duplex-test-support/fixtures/tracking.client';
import { Status, TrackerChannel } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { NO_CHECKS, UntrackedPortDriver, restoreMocksAndTimers } from '@typeport/duplex-test-support/harness/channel';
import { strategyLimits, strategyOptions } from '../support/channel/tracking.js';

class FifoSingleFrameStrategy implements OrderedStrategy {
  readonly targetBytes: number;
  #active: number[] = [];

  constructor(fragmentSize: number) {
    this.targetBytes = fragmentSize;
  }

  getFlushThreshold(): number {
    return this.targetBytes;
  }

  begin(ready: readonly number[], queues: OrderedQueues): void {
    this.#active = ready.filter((index) => queues.getFrontBundle(index) !== undefined);
  }

  plan(queues: OrderedQueues, grants: OutboxGrant[]): boolean {
    grants.length = 0;

    for (const index of this.#active) {
      const bundle = queues.getFrontBundle(index);

      if (bundle === undefined) continue;
      grants.push(OutboxGrant.singleFrame(index, bundle, this.targetBytes));

      return true;
    }

    return false;
  }

  exclude(outbox: number): void {
    const position = this.#active.indexOf(outbox);

    if (position < 0) return;
    this.#active.splice(position, 1);
  }

  commit(queues: OrderedQueues): void {
    this.#active = this.#active.filter((index) => queues.getFrontBundle(index) !== undefined);
  }

  reset(): void {
    this.#active.length = 0;
  }
}

class TestCalculator extends provider.CalculatorRouter {
  readonly logs: string[] = [];

  override handleAdd(message: provider.Add): bigint {
    return message.a + message.b;
  }

  override handleLog(message: provider.Log): void {
    this.logs.push(message.text);
  }

  override async handleSum(_message: provider.Sum, terms: IncomingStream<void, bigint>): Promise<bigint> {
    let total = 0n;

    for await (const value of terms) total += value;

    return total;
  }

  override async handleCount(
    message: provider.Count,
    stream: ResponseWriter<Phase, number>,
    _next: NextHandler<bigint>
  ): Promise<bigint> {
    stream.start(Phase.Active);
    for (let i = 1; i <= message.to; i += 1) await stream.send(i);

    return BigInt((message.to * (message.to + 1)) / 2);
  }
}

afterEach(restoreMocksAndTimers);

describe('pluggable ordered delivery strategy', () => {
  it('should run requests, fragmentation, streams and snapshots with a custom ordered strategy', async () => {
    const { port1, port2 } = new MessageChannel();
    let created = 0;

    const factory: OrderedStrategyFactory = () => {
      created += 1;

      return new FifoSingleFrameStrategy(128);
    };

    const clientOwner = Transport.prepare(new UntrackedPortDriver(port1), { orderedStrategy: factory });
    const providerOwner = Transport.prepare(new UntrackedPortDriver(port2), { orderedStrategy: factory });
    const statuses: string[] = [];
    const router = new TestCalculator();

    providerOwner.transport.registerStrategy(new SnapshotStrategy(strategyLimits));

    const user = new client.UserChannel(clientOwner.transport, { ...NO_CHECKS, streamWindow: 2 });

    user.use(
      new (class extends client.UserRouter {
        override handleConfirm(message: client.Confirm): boolean {
          return message.question === 'continue?';
        }
      })()
    );

    const calculator = new provider.CalculatorChannel(providerOwner.transport, { ...NO_CHECKS, streamWindow: 2 });

    calculator.use(router);

    const observer = new ObserverChannel(clientOwner.transport, NO_CHECKS);

    observer.use(
      new (class extends ObserverRouter {
        override handleStatus(message: ClientStatus): void {
          statuses.push(message.text);
        }
      })()
    );

    const tracker = new TrackerChannel(providerOwner.transport, NO_CHECKS);

    try {
      expect(created).toBe(2);
      clientOwner.start();
      providerOwner.start();

      await vi.waitFor(() => expect(tracker.connection).toBeDefined());
      tracker.bindDelivery(Status, SnapshotStrategy, strategyOptions);

      const largeText = 'x'.repeat(600);

      user.send(new client.Log({ text: largeText }));
      tracker.send(new Status({ text: 'latest-snapshot', entityId: 1 }));

      const { stream: sumStream, response: sumResponse } = user.send(new client.Sum());
      const countStream = user.send(new client.Count({ to: 5 }));

      const [sumValue, addValue, confirmValue, counted] = await Promise.all([
        (async () => {
          for (let i = 1n; i <= 5n; i += 1n) await sumStream.send(i);
          await sumStream.end(undefined);

          return sumResponse;
        })(),
        user.send(new client.Add({ a: 19n, b: 23n })),
        calculator.send(new provider.Confirm({ question: 'continue?' })),
        (async () => {
          const items: number[] = [];

          for await (const item of countStream) items.push(item);

          return items;
        })()
      ]);

      await vi.waitFor(() => expect(router.logs).toContain(largeText));
      await vi.waitFor(() => expect(statuses).toContain('latest-snapshot'));

      expect(addValue).toBe(42n);
      expect(confirmValue).toBe(true);
      expect(sumValue).toBe(15n);
      expect(counted).toEqual([1, 2, 3, 4, 5]);
      expect(await countStream.end()).toBe(15n);
      expect(observer.connection).toBeDefined();
    } finally {
      clientOwner.dispose();
      providerOwner.dispose();
      port1.close();
      port2.close();
    }
  });
});
