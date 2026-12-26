import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { Location, Notice, Status } from '../tracking.provider.generated.js';
import { restoreMocksAndTimers, settle, zeroRandomValues } from '../support/channel.js';
import { AdvanceQueue, FixedDeadline, ManualExpiry } from '../../../duplex-transport/test/support/deadlines.js';
import { createLocation } from '../support/channel/tracking.js';
import { encodeBody } from '../support/frames.js';
import { createOverdue, createSchedule, Sequence } from '../support/scheduling.js';

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

it('should_expire_an_unready_frame_once_during_ordered_flushes', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();
  const manual = new ManualExpiry();
  const notice = new Notice({ text: 'ordered' });

  transport.registerStrategy(manual);
  tracker.bindDelivery(Location, ManualExpiry, 80);
  tracker.offerDelivery(createLocation());
  await vi.advanceTimersByTimeAsync(5);
  expect(manual.advances).toEqual([5]);
  expect(manual.getStats()).toBe(true);
  await vi.advanceTimersByTimeAsync(95);
  tracker.send(notice);
  await settle();
  expect(manual.advances).toEqual([5, 100]);
  expect(manual.getStats()).toBe(false);

  driver.queuedBytes = MAX_BUFFERED_BYTES - 1;
  tracker.send(notice);
  await settle();
  expect(manual.advances).toEqual([5, 100]);
  expect(driver.take()).toHaveLength(2);
  expect(timers.delays).toEqual([5]);
});

it.each([
  ['offer', false],
  ['flush', false],
  ['send', false],
  ['offer', true],
  ['flush', true],
  ['send', true]
] as const)('should_advance_an_unchanged_deadline_once (%s, inline: %s)', async (operation, isInline) => {
  const { driver, tracker, scheduler, overdue, timers } = await createOverdue();
  const location = createLocation();
  const schedule = scheduler.scheduleTimeout;

  if (isInline) {
    scheduler.scheduleTimeout = (delay, task) => {
      if (delay > 0) return schedule(delay, task);
      task();

      return () => {};
    };
  }

  overdue.onAdvance = () => {
    if (operation === 'offer') expect(tracker.offerDelivery(location)).toBe('replaced');
    else if (operation === 'flush') tracker.flushDelivery();
    else tracker.sendPrompt(new Notice({ text: 'ordered' }));
  };

  tracker.offerDelivery(location);
  await vi.advanceTimersByTimeAsync(10);
  expect(overdue.advanceCount).toBe(1);
  expect(driver.take()).toHaveLength(operation === 'send' ? 1 : 0);
  await vi.advanceTimersByTimeAsync(50);
  expect(overdue.advanceCount).toBe(1);
  expect(timers.wakeups).toBe(1);
});

it('should_not_repeat_an_overdue_deadline_when_time_passes_before_the_flush', async () => {
  const { driver, tracker, scheduler, overdue } = await createOverdue();
  let now = 0;

  scheduler.getTime = () => now;
  overdue.onAdvance = () => {
    now++;
    tracker.sendPrompt(new Notice({ text: 'ordered' }));
  };

  tracker.offerDelivery(createLocation());
  now = 10;
  await vi.advanceTimersByTimeAsync(10);
  expect(overdue.advanceCount).toBe(1);
  expect(driver.take()).toHaveLength(1);
});

it('should_select_a_frame_offered_during_an_advance_once', async () => {
  const { driver, tracker, overdue } = await createOverdue(true);
  const location = createLocation();

  overdue.onAdvance = () => void tracker.offerDelivery(location);
  tracker.offerDelivery(location);
  await settle();
  expect(overdue.getStats()).toBe(1);
  await vi.advanceTimersByTimeAsync(20);
  expect(overdue.advanceCount).toBe(1);
  expect(overdue.getStats()).toBe(2);
  expect(driver.take()).toHaveLength(2);
});

it('should_advance_again_after_selecting_an_earlier_offer', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();
  const location = createLocation();
  const queue = new AdvanceQueue();
  const advance = vi.spyOn(queue, 'advance');

  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'other strategy' }));
  tracker.offerDelivery(location);
  tracker.offerDelivery(location);
  await vi.advanceTimersByTimeAsync(20);
  expect(queue.getStats()).toBe(2);
  expect(driver.take()).toHaveLength(2);
  expect(advance).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(80);
  expect(timers.wakeups).toBe(3);
  expect(advance).toHaveBeenCalledTimes(2);
});

it('should_process_a_deadline_changed_by_the_final_selection', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();
  const queue = new AdvanceQueue();
  const advance = vi.spyOn(queue, 'advance');

  queue.selectionDeadline = 0;
  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  tracker.offerDelivery(createLocation());
  await vi.advanceTimersByTimeAsync(20);
  expect(driver.take()).toHaveLength(1);
  expect(advance).toHaveBeenCalledTimes(2);
  expect(timers.delays).toEqual([10, 0]);
});

it('should_not_repeat_a_failed_advance_after_partial_selection', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();
  const queue = new AdvanceQueue();
  const advance = vi.spyOn(queue, 'advance');
  const failure = new Error('advance');
  const report = vi.fn(() => true);

  handleError.add(queue, report);
  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  queue.onAdvance = () => {
    throw failure;
  };

  tracker.offerDelivery(createLocation());
  tracker.offerDelivery(new Location({ x: 1, y: 1, entityId: 2 }));
  vi.advanceTimersByTime(10);
  queue.onAdvance = undefined;
  await vi.advanceTimersByTimeAsync(50);
  expect(driver.take()).toHaveLength(1);
  expect(queue.getStats()).toBe(1);
  expect(advance).toHaveBeenCalledTimes(1);
  expect(report).toHaveBeenCalledExactlyOnceWith(failure);
  expect(timers.delays).toEqual([10]);
});

it('should_advance_only_the_remaining_frames_after_an_ordered_write', async () => {
  const { driver, tracker, transport, timers } = await createSchedule();
  const queue = new AdvanceQueue();
  const advance = vi.spyOn(queue, 'advance');
  const notice = new Notice({ text: 'ordered' });
  const location = createLocation();
  const second = new Location({ x: 1, y: 1, entityId: 2 });

  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  queue.onAdvance = () => {
    queue.onAdvance = undefined;
    tracker.sendPrompt(notice);
  };

  tracker.offerDelivery(new Status({ entityId: 1, text: 'other strategy' }));
  tracker.offerDelivery(location);
  tracker.offerDelivery(second);
  await vi.advanceTimersByTimeAsync(20);
  expect(queue.getStats()).toBe(2);
  expect(advance).toHaveBeenCalledTimes(2);
  expect(timers.wakeups).toBe(2);
  expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
    { body: encodeBody(notice) },
    { body: encodeBody(location) },
    { body: encodeBody(second) }
  ]);
});

it('should_advance_a_first_offer_made_on_an_empty_overdue_strategy', async () => {
  const { driver, tracker, transport } = await createSchedule();
  const location = createLocation();
  const queue = new AdvanceQueue();
  const advance = vi.spyOn(queue, 'advance');

  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  queue.onAdvance = () => {
    queue.onAdvance = undefined;
    tracker.offerDelivery(location);
  };

  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  await vi.advanceTimersByTimeAsync(20);
  expect(queue.getStats()).toBe(1);
  expect(advance).toHaveBeenCalledTimes(2);
  expect(driver.take()).toHaveLength(1);
});

it('should_schedule_an_immediate_offer_after_the_strategy_clears_its_deadline', async () => {
  const { driver, tracker, transport, scheduler, timers } = await createSchedule();
  const location = createLocation();
  const sequence = new Sequence();
  const advance = sequence.advance.bind(sequence);
  let now = 0;

  scheduler.getTime = () => now;
  sequence.deadline = 5;
  transport.registerStrategy(sequence);
  tracker.bindDelivery(Location, Sequence, 80);
  vi.spyOn(sequence, 'advance').mockImplementationOnce(() => {
    advance();
    tracker.offerDelivery(location);
  });
  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  now = 5;
  await vi.advanceTimersByTimeAsync(10);
  expect(sequence.getStats()).toBe(0);
  expect(driver.take()).toHaveLength(1);
  expect(timers.wakeups).toBe(2);
});

it('should_advance_a_sibling_again_for_a_new_offer_after_its_own_flush', async () => {
  const { driver, tracker, transport, scheduler } = await createSchedule();
  const location = createLocation();
  const queue = new AdvanceQueue();
  const overdue = new FixedDeadline();
  let now = 0;

  scheduler.getTime = () => now;
  transport.registerStrategy(queue);
  tracker.bindDelivery(Location, AdvanceQueue, 80);
  transport.registerStrategy(overdue);
  queue.onAdvance = () => tracker.flushDelivery();
  overdue.onAdvance = () => void tracker.offerDelivery(location);
  tracker.offerDelivery(location);
  now = 10;
  await vi.advanceTimersByTimeAsync(20);
  expect(queue.getStats()).toBe(2);
  expect(driver.take()).toHaveLength(2);
  expect(overdue.advanceCount).toBe(1);
});

it('should_expire_a_sibling_key_before_an_offer_during_an_advance', async () => {
  const { tracker, scheduler, snapshots, overdue } = await createOverdue();
  const status = new Status({ entityId: 1, text: 'one' });
  const results: string[] = [];
  let now = -90;

  scheduler.getTime = () => now;
  tracker.offerDelivery(status);
  now = 10;
  overdue.onAdvance = () => results.push(tracker.offerDelivery(status));
  tracker.offerDelivery(createLocation());
  expect(results).toEqual(['stored']);
  expect(snapshots.getStats().expired).toBe(1);
});

it.each([1, 2])('should_deliver_a_new_immediate_deadline_created_during_an_advance (offers: %i)', async (count) => {
  const { driver, tracker, transport } = await createSchedule();
  const location = createLocation();
  const sequence = new Sequence();
  const overdue = new FixedDeadline();

  transport.registerStrategy(sequence);
  tracker.bindDelivery(Location, Sequence, 80);
  transport.registerStrategy(overdue);
  overdue.onAdvance = () => {
    for (let i = 0; i < count; i++) tracker.offerDelivery(location);
  };

  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  await vi.advanceTimersByTimeAsync(20);
  expect(overdue.advanceCount).toBe(1);
  expect(sequence.getStats()).toBe(0);
  expect(driver.take()).toHaveLength(count);
});

it('should_keep_sibling_deadlines_after_an_advance_throws', async () => {
  const { tracker, snapshots, overdue } = await createOverdue();
  const failure = new Error('advance');
  const report = vi.fn(() => true);

  handleError.add(overdue, report);
  overdue.onAdvance = () => {
    throw failure;
  };

  tracker.offerDelivery(new Status({ entityId: 1, text: 'one' }));
  vi.advanceTimersByTime(10);
  overdue.onAdvance = undefined;
  await vi.advanceTimersByTimeAsync(89);
  expect(snapshots.getStats().expired).toBe(0);
  await vi.advanceTimersByTimeAsync(1);
  expect(snapshots.getStats().expired).toBe(1);
  expect(overdue.advanceCount).toBe(1);
  expect(report).toHaveBeenCalledExactlyOnceWith(failure);
});
