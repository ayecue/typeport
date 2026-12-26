import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { CalculatorChannel, CalculatorRouter } from '../calculator.provider.generated.js';
import { Location, Status } from '../tracking.provider.generated.js';
import {
  addFrame,
  CONNECTION,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { FirstValue } from '../../../duplex-transport/test/support/first-value.js';
import { encodeBody } from '../support/frames.js';
import { createSchedule, Sequence } from '../support/scheduling.js';

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

it('should_expire_before_offering_at_the_deadline', async () => {
  const { driver, tracker, snapshots, scheduler } = await createSchedule();
  const other = new Status({ entityId: 2, text: 'two' });
  const next = new Status({ entityId: 1, text: 'new' });
  let now = 0;

  scheduler.getTime = () => now;
  tracker.offerDelivery(new Status({ entityId: 1, text: 'old' }));
  now = 20;
  tracker.offerDelivery(other);

  const { pendingBytes } = snapshots.getStats();

  driver.queuedBytes = MAX_BUFFERED_BYTES;
  tracker.flushDelivery();
  await settle();
  expect(driver.take()).toHaveLength(0);
  now = 100;
  driver.queuedBytes = MAX_BUFFERED_BYTES - pendingBytes;
  expect(tracker.offerDelivery(next)).toBe('stored');
  expect(snapshots.getStats()).toMatchObject({ expired: 1, pendingBytes });
  driver.queuedBytes = 0;
  tracker.flushDelivery();
  await settle();
  expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
    { body: encodeBody(other) },
    { body: encodeBody(next) }
  ]);
});

it('should_preserve_future_deadlines_after_an_overdue_strategy', async () => {
  const { tracker, transport, snapshots, timers } = await createSchedule(40);
  const stale = new FirstValue();

  Object.defineProperty(stale, 'deadline', { value: 5 });
  transport.registerStrategy(stale);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  vi.advanceTimersByTime(5);
  expect(timers.delays).toEqual([5, 35]);
  await vi.advanceTimersByTimeAsync(35);
  expect(timers.wakeups).toBe(2);
  expect(snapshots.getStats().committed).toBe(1);
});

it('should_resume_delivery_on_notification_without_a_waiting_writer', async () => {
  const { driver, tracker, timers } = await createSchedule();

  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  tracker.flushDelivery();
  await settle();
  expect(driver.take()).toHaveLength(0);
  driver.queuedBytes = 0;
  driver.resumeWrites();
  expect(driver.take()).toHaveLength(1);
  expect(timers.delays).toEqual([100]);
});

it('should_poll_for_delivery_without_a_waiting_writer', async () => {
  const { driver, tracker, timers } = await createSchedule();

  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  tracker.flushDelivery();
  await vi.advanceTimersByTimeAsync(10);
  expect(driver.take()).toHaveLength(0);
  driver.queuedBytes = 0;
  await vi.advanceTimersByTimeAsync(10);
  expect(driver.take()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(100);
  expect(timers.wakeups).toBe(2);
});

it.each([false, true])('should_share_capacity_polling_with_a_waiting_writer (notifications: %s)', async (notifies) => {
  const { driver, tracker, timers, transport } = await createSchedule();
  const calculator = new CalculatorChannel(transport, NO_CHECKS);
  let respond!: (value: bigint) => void;
  const result = new Promise<bigint>((resolve) => {
    respond = resolve;
  });

  calculator.use(
    new (class extends CalculatorRouter {
      override handleAdd() {
        return result;
      }
    })()
  );
  driver.deliver(Role.Provider, NO_CONNECTION, open());
  await settle();
  driver.take();
  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(notifies);
  driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  respond(3n);
  await settle();
  tracker.flushDelivery();
  expect(timers.delays).toEqual(notifies ? [100] : [100, 10]);
  await vi.advanceTimersByTimeAsync(10);
  expect(timers.wakeups).toBe(notifies ? 0 : 1);
  expect(driver.take()).toHaveLength(0);
  driver.queuedBytes = 0;
  if (notifies) driver.resumeWrites();
  await vi.advanceTimersByTimeAsync(10);

  const kinds = driver.take().flatMap((batch) => batch.frames.map((frame) => frame.kind));

  expect(kinds).toHaveLength(2);
  expect(kinds).toContain(FrameKind.Message);
  expect(kinds).toContain(FrameKind.ResponseEnd);
  await vi.advanceTimersByTimeAsync(100);
  expect(timers.wakeups).toBe(notifies ? 0 : 2);
});

it('should_preserve_flush_and_expiry_timers_under_pressure', async () => {
  const { driver, tracker, snapshots, timers } = await createSchedule(40);

  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  await vi.advanceTimersByTimeAsync(100);
  expect(snapshots.getStats().expired).toBe(1);
  expect(timers.delays).toEqual([40, 60]);
  expect(timers.wakeups).toBe(2);
  expect(driver.take()).toHaveLength(0);
});

it('should_stop_polling_when_the_driver_guarantees_a_notification', async () => {
  const { driver, tracker, timers } = await createSchedule();

  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  tracker.flushDelivery();
  await vi.advanceTimersByTimeAsync(10);
  expect(timers.wakeups).toBe(1);
  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
  driver.resumeWrites();
  await vi.advanceTimersByTimeAsync(30);
  expect(timers.wakeups).toBe(1);
  driver.queuedBytes = 0;
  driver.resumeWrites();
  expect(driver.take()).toHaveLength(1);
});

it('should_reject_the_offer_if_advance_disconnects_the_transport', async () => {
  const { driver, tracker, snapshots, transport, scheduler, timers } = await createSchedule();
  const stale = new FirstValue();

  Object.defineProperty(stale, 'deadline', { value: 5 });
  vi.spyOn(stale, 'advance').mockImplementationOnce(() => driver.disconnect());
  transport.registerStrategy(stale);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  scheduler.getTime = () => 5;
  expect(() => tracker.offerDelivery(new Status({ entityId: 1, text: 'two' }))).toThrow();
  expect(snapshots.getStats().pendingBytes).toBe(0);
  await vi.advanceTimersByTimeAsync(100);
  expect(timers.wakeups).toBe(0);
});

it('should_preserve_an_immediate_offer_during_submission', async () => {
  const { driver, tracker, timers } = await createSchedule(undefined, ({ now, key, maxAge }) => ({
    kind: 'insert',
    deadline: now + (key === 1 ? 5 : 0),
    expires: now + maxAge
  }));
  const first = new Status({ entityId: 1, text: 'one' });
  const second = new Status({ entityId: 2, text: 'two' });
  const submit = driver.submit.bind(driver);

  vi.spyOn(driver, 'submit').mockImplementationOnce((...args) => {
    const result = submit(...args);

    expect(tracker.offerDelivery(second)).toBe('stored');

    return result;
  });
  tracker.offerDelivery(first);
  await vi.advanceTimersByTimeAsync(6);
  expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
    { body: encodeBody(first) },
    { body: encodeBody(second) }
  ]);
  expect(timers.delays.slice(0, 3)).toEqual([5, 95, 0]);
});

it('should_process_a_deadline_created_by_selection', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();

  transport.registerStrategy(new Sequence());
  tracker.bindDelivery(Location, Sequence, 80);
  for (const entityId of [1, 2]) tracker.offerDelivery(new Location({ x: 0, y: 0, entityId }));
  await settle();
  expect(driver.take()).toHaveLength(1);
  await vi.advanceTimersByTimeAsync(0);
  expect(driver.take()).toHaveLength(1);
  expect(timers.delays).toEqual([0]);
});

it('should_rotate_ready_strategies_after_a_stale_deadline', async () => {
  const { driver, tracker, transport, timers } = await createSchedule(40);
  const stale = new FirstValue();
  const status = new Status({ entityId: 1, text: 'one' });
  const location = new Location({ x: 0, y: 0, entityId: 2 });

  Object.defineProperty(stale, 'deadline', { value: 5 });
  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
  transport.registerStrategy(stale);
  tracker.bindDelivery(Location, FirstValue, 80);
  tracker.offerDelivery(status);
  tracker.offerDelivery(location);
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  await settle();
  await vi.advanceTimersByTimeAsync(40);
  expect(timers.delays).toEqual([5, 35, 60]);
  expect(driver.take()).toHaveLength(0);
  driver.queuedBytes = 0;
  driver.resumeWrites();
  await settle();
  expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
    { body: encodeBody(status) },
    { body: encodeBody(location) }
  ]);
  await vi.advanceTimersByTimeAsync(100);
  expect(stale.getStats()).toBe(1);
});

it('should_poll_through_a_non_notifying_writable_transition', async () => {
  const { driver, tracker, timers } = await createSchedule();
  const writable = vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(true);

  vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(false);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  driver.queuedBytes = MAX_BUFFERED_BYTES;
  tracker.flushDelivery();
  writable.mockReturnValue(false);
  await vi.advanceTimersByTimeAsync(10);
  expect(driver.take()).toHaveLength(0);
  driver.queuedBytes = 0;
  writable.mockReturnValue(true);
  await vi.advanceTimersByTimeAsync(10);
  expect(driver.take()).toHaveLength(1);
  expect(timers.delays).toEqual([100, 10, 10]);
});
