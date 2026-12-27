import { DeliveryStatus, MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';
import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';

import { Location, Notice, Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { restoreMocksAndTimers, settle, zeroRandomValues } from '@typeport/duplex-test-support/harness/channel';
import { AdvanceQueue, FixedDeadline, ManualExpiry } from '@typeport/duplex-test-support/harness/deadlines';
import { createLocation } from '../support/channel/tracking.js';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { createOverdue, createSchedule, Sequence } from '../support/scheduling.js';

describe('delivery deadlines', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should expire an unready frame once during ordered flushes', async () => {
    const { driver, tracker, transport, timers } = await createSchedule();
    const manual = new ManualExpiry();
    const notice = new Notice({ text: 'ordered' });

    transport.registerStrategy(manual);
    tracker.bindDelivery(Location, ManualExpiry, 80);
    tracker.submitDelivery(createLocation());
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
    ['submit', false],
    ['flush', false],
    ['send', false],
    ['submit', true],
    ['flush', true],
    ['send', true]
  ] as const)('should advance an unchanged deadline once (%s, inline: %s)', async (operation, isInline) => {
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
      if (operation === 'submit') expect(tracker.submitDelivery(location)).toBe(DeliveryStatus.Replaced);
      else if (operation === 'flush') tracker.flushDelivery();
      else tracker.sendPrompt(new Notice({ text: 'ordered' }));
    };

    tracker.submitDelivery(location);
    await vi.advanceTimersByTimeAsync(10);
    expect(overdue.advanceCount).toBe(1);
    expect(driver.take()).toHaveLength(operation === 'send' ? 1 : 0);
    await vi.advanceTimersByTimeAsync(50);
    expect(overdue.advanceCount).toBe(1);
    expect(timers.wakeups).toBe(1);
  });

  it('should not repeat an overdue deadline when time passes before the flush', async () => {
    const { driver, tracker, scheduler, overdue } = await createOverdue();
    let now = 0;

    scheduler.getTime = () => now;
    overdue.onAdvance = () => {
      now++;
      tracker.sendPrompt(new Notice({ text: 'ordered' }));
    };

    tracker.submitDelivery(createLocation());
    now = 10;
    await vi.advanceTimersByTimeAsync(10);
    expect(overdue.advanceCount).toBe(1);
    expect(driver.take()).toHaveLength(1);
  });

  it('should select a frame submitted during an advance once', async () => {
    const { driver, tracker, overdue } = await createOverdue(true);
    const location = createLocation();

    overdue.onAdvance = () => void tracker.submitDelivery(location);
    tracker.submitDelivery(location);
    await settle();
    expect(overdue.getStats()).toBe(1);
    await vi.advanceTimersByTimeAsync(20);
    expect(overdue.advanceCount).toBe(1);
    expect(overdue.getStats()).toBe(2);
    expect(driver.take()).toHaveLength(2);
  });

  it('should advance again after selecting an earlier submission', async () => {
    const { driver, tracker, transport, timers } = await createSchedule();
    const location = createLocation();
    const queue = new AdvanceQueue();
    const advance = vi.spyOn(queue, 'advance');

    transport.registerStrategy(queue);
    tracker.bindDelivery(Location, AdvanceQueue, 80);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'other strategy' }));
    tracker.submitDelivery(location);
    tracker.submitDelivery(location);
    await vi.advanceTimersByTimeAsync(20);
    expect(queue.getStats()).toBe(2);
    expect(driver.take()).toHaveLength(2);
    expect(advance).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(80);
    expect(timers.wakeups).toBe(3);
    expect(advance).toHaveBeenCalledTimes(2);
  });

  it('should process a deadline changed by the final selection', async () => {
    const { driver, tracker, transport, timers } = await createSchedule();
    const queue = new AdvanceQueue();
    const advance = vi.spyOn(queue, 'advance');

    queue.selectionDeadline = 0;
    transport.registerStrategy(queue);
    tracker.bindDelivery(Location, AdvanceQueue, 80);
    tracker.submitDelivery(createLocation());
    await vi.advanceTimersByTimeAsync(20);
    expect(driver.take()).toHaveLength(1);
    expect(advance).toHaveBeenCalledTimes(2);
    expect(timers.delays).toEqual([10, 0]);
  });

  it('should not repeat a failed advance after partial selection', async () => {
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

    tracker.submitDelivery(createLocation());
    tracker.submitDelivery(new Location({ x: 1, y: 1, entityId: 2 }));
    vi.advanceTimersByTime(10);
    queue.onAdvance = undefined;
    await vi.advanceTimersByTimeAsync(50);
    expect(driver.take()).toHaveLength(1);
    expect(queue.getStats()).toBe(1);
    expect(advance).toHaveBeenCalledTimes(1);
    expect(report).toHaveBeenCalledExactlyOnceWith(failure);
    expect(timers.delays).toEqual([10]);
  });

  it('should advance only the remaining frames after an ordered write', async () => {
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

    tracker.submitDelivery(new Status({ entityId: 1, text: 'other strategy' }));
    tracker.submitDelivery(location);
    tracker.submitDelivery(second);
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

  it('should advance a first submission made on an empty overdue strategy', async () => {
    const { driver, tracker, transport } = await createSchedule();
    const location = createLocation();
    const queue = new AdvanceQueue();
    const advance = vi.spyOn(queue, 'advance');

    transport.registerStrategy(queue);
    tracker.bindDelivery(Location, AdvanceQueue, 80);
    queue.onAdvance = () => {
      queue.onAdvance = undefined;
      tracker.submitDelivery(location);
    };

    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    await vi.advanceTimersByTimeAsync(20);
    expect(queue.getStats()).toBe(1);
    expect(advance).toHaveBeenCalledTimes(2);
    expect(driver.take()).toHaveLength(1);
  });

  it('should schedule an immediate submission after the strategy clears its deadline', async () => {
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
      tracker.submitDelivery(location);
    });
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    now = 5;
    await vi.advanceTimersByTimeAsync(10);
    expect(sequence.getStats()).toBe(0);
    expect(driver.take()).toHaveLength(1);
    expect(timers.wakeups).toBe(2);
  });

  it('should advance a sibling again for a new submission after its own flush', async () => {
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
    overdue.onAdvance = () => void tracker.submitDelivery(location);
    tracker.submitDelivery(location);
    now = 10;
    await vi.advanceTimersByTimeAsync(20);
    expect(queue.getStats()).toBe(2);
    expect(driver.take()).toHaveLength(2);
    expect(overdue.advanceCount).toBe(1);
  });

  it('should expire a sibling key before a submission during an advance', async () => {
    const { tracker, scheduler, snapshots, overdue } = await createOverdue();
    const status = new Status({ entityId: 1, text: 'one' });
    const results: DeliveryStatus[] = [];
    let now = -90;

    scheduler.getTime = () => now;
    tracker.submitDelivery(status);
    now = 10;
    overdue.onAdvance = () => results.push(tracker.submitDelivery(status));
    tracker.submitDelivery(createLocation());
    expect(results).toEqual([DeliveryStatus.Stored]);
    expect(snapshots.getStats().expired).toBe(1);
  });

  it.each([1, 2])(
    'should deliver a new immediate deadline created during an advance (submissions: %i)',
    async (count) => {
      const { driver, tracker, transport } = await createSchedule();
      const location = createLocation();
      const sequence = new Sequence();
      const overdue = new FixedDeadline();

      transport.registerStrategy(sequence);
      tracker.bindDelivery(Location, Sequence, 80);
      transport.registerStrategy(overdue);
      overdue.onAdvance = () => {
        for (let i = 0; i < count; i++) tracker.submitDelivery(location);
      };

      tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
      await vi.advanceTimersByTimeAsync(20);
      expect(overdue.advanceCount).toBe(1);
      expect(sequence.getStats()).toBe(0);
      expect(driver.take()).toHaveLength(count);
    }
  );

  it('should keep sibling deadlines after an advance throws', async () => {
    const { tracker, snapshots, overdue } = await createOverdue();
    const failure = new Error('advance');
    const report = vi.fn(() => true);

    handleError.add(overdue, report);
    overdue.onAdvance = () => {
      throw failure;
    };

    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    vi.advanceTimersByTime(10);
    overdue.onAdvance = undefined;
    await vi.advanceTimersByTimeAsync(89);
    expect(snapshots.getStats().expired).toBe(0);
    await vi.advanceTimersByTimeAsync(1);
    expect(snapshots.getStats().expired).toBe(1);
    expect(overdue.advanceCount).toBe(1);
    expect(report).toHaveBeenCalledExactlyOnceWith(failure);
  });
});
