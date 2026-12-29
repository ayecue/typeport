import { type DeliveryStrategy, type DeliverySubmission, Selection } from '@typeport/duplex-strategy';
import { SnapshotStrategy, type DeliveryPolicy } from '@typeport/duplex-strategy-snapshot';

import { FixedDeadline } from '@typeport/duplex-test-support/harness/deadlines';
import { Location, Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { createTracker } from '@typeport/duplex-test-support/harness/tracking';

export async function createSchedule(interval?: number, policy?: DeliveryPolicy) {
  const { transport, driver, scheduler, tracker } = await createTracker();
  const limits = { keys: 3, bytes: 160, updateBytes: 80 };
  const snapshots = new SnapshotStrategy(limits, policy);
  const timers = { delays: [] as number[], wakeups: 0 };
  const schedule = scheduler.scheduleTimeout.bind(scheduler);

  scheduler.scheduleTimeout = (delay, task) => {
    timers.delays.push(delay);

    return schedule(delay, () => {
      timers.wakeups++;
      task();
    });
  };

  transport.registerStrategy(snapshots);
  tracker.bindDelivery(Status, SnapshotStrategy, {
    limits,
    maxAge: 100,
    ...(interval === undefined ? {} : { interval })
  });

  return { driver, tracker, transport, scheduler, snapshots, timers };
}

export async function createOverdue(isReady = false) {
  const schedule = await createSchedule();
  const overdue = new FixedDeadline(isReady);

  schedule.transport.registerStrategy(overdue);
  schedule.tracker.bindDelivery(Location, FixedDeadline, 80);

  return { ...schedule, overdue };
}

export class Sequence implements DeliveryStrategy<number, number> {
  readonly #frames: { id: symbol; now: number }[] = [];
  deadline = Infinity;

  get isReady(): boolean {
    return this.#frames.length > 1 || (this.#frames.length > 0 && this.deadline === Infinity);
  }

  getStats(): number {
    return this.#frames.length;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    submission.store((id) => {
      this.#frames.push({ id, now: submission.now });
      this.deadline = submission.now;
    });
  }

  select(include: (handle: symbol) => Selection): void {
    const first = this.#frames[0];

    if (!first || include(first.id) !== Selection.Accepted) return;
    this.#frames.shift();
    this.deadline = this.#frames[0]?.now ?? Infinity;
  }

  advance(): void {
    this.deadline = Infinity;
  }

  flush(): void {}

  invalidate(): undefined {
    return undefined;
  }

  release(): void {
    this.#frames.length = 0;
    this.deadline = Infinity;
  }
}
