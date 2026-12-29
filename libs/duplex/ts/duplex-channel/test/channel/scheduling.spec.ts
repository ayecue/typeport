import { ProposalKind } from '@typeport/duplex-strategy-snapshot';
import { DeliveryStatus, MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { CalculatorChannel, CalculatorRouter } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { Location, Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import {
  addFrame,
  CONNECTION,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { createSchedule, Sequence } from '../support/scheduling.js';

describe('delivery scheduling', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should expire before submitting at the deadline', async () => {
    const { driver, tracker, snapshots, scheduler } = await createSchedule();
    const other = new Status({ entityId: 2, text: 'two' });
    const next = new Status({ entityId: 1, text: 'new' });
    let now = 0;

    scheduler.getTime = () => now;
    tracker.submitDelivery(new Status({ entityId: 1, text: 'old' }));
    now = 20;
    tracker.submitDelivery(other);

    const { pendingBytes } = snapshots.getStats();

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    tracker.flushDelivery();
    await settle();
    expect(driver.take()).toHaveLength(0);
    now = 100;
    driver.queuedBytes = MAX_BUFFERED_BYTES - pendingBytes;
    expect(tracker.submitDelivery(next)).toBe(DeliveryStatus.Stored);
    expect(snapshots.getStats()).toMatchObject({ expired: 1, pendingBytes });
    driver.queuedBytes = 0;
    tracker.flushDelivery();
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
      { body: encodeBody(other) },
      { body: encodeBody(next) }
    ]);
  });

  it('should preserve future deadlines after an overdue strategy', async () => {
    const { tracker, transport, snapshots, timers } = await createSchedule(40);
    const stale = new FirstValue();

    Object.defineProperty(stale, 'deadline', { value: 5 });
    transport.registerStrategy(stale);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    vi.advanceTimersByTime(5);
    expect(timers.delays).toEqual([5, 35]);
    await vi.advanceTimersByTimeAsync(35);
    expect(timers.wakeups).toBe(2);
    expect(snapshots.getStats().committed).toBe(1);
  });

  it('should resume delivery on notification without a waiting writer', async () => {
    const { driver, tracker, timers } = await createSchedule();

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    tracker.flushDelivery();
    await settle();
    expect(driver.take()).toHaveLength(0);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    expect(driver.take()).toHaveLength(1);
    expect(timers.delays).toEqual([100]);
  });

  it('should poll for delivery without a waiting writer', async () => {
    const { driver, tracker, timers } = await createSchedule();

    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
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

  it.each([false, true])(
    'should share capacity polling with a waiting writer (notifications: %s)',
    async (notifies) => {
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
      tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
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
    }
  );

  it('should preserve flush and expiry timers under pressure', async () => {
    const { driver, tracker, snapshots, timers } = await createSchedule(40);

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    await vi.advanceTimersByTimeAsync(100);
    expect(snapshots.getStats().expired).toBe(1);
    expect(timers.delays).toEqual([40, 60]);
    expect(timers.wakeups).toBe(2);
    expect(driver.take()).toHaveLength(0);
  });

  it('should stop polling when the driver guarantees a notification', async () => {
    const { driver, tracker, timers } = await createSchedule();

    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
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

  it('should reject the submission if advance disconnects the transport', async () => {
    const { driver, tracker, snapshots, transport, scheduler, timers } = await createSchedule();
    const stale = new FirstValue();

    Object.defineProperty(stale, 'deadline', { value: 5 });
    vi.spyOn(stale, 'advance').mockImplementationOnce(() => driver.disconnect());
    transport.registerStrategy(stale);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
    scheduler.getTime = () => 5;
    expect(() => tracker.submitDelivery(new Status({ entityId: 1, text: 'two' }))).toThrow();
    expect(snapshots.getStats().pendingBytes).toBe(0);
    await vi.advanceTimersByTimeAsync(100);
    expect(timers.wakeups).toBe(0);
  });

  it('should preserve an immediate update during driver submission', async () => {
    const { driver, tracker, timers } = await createSchedule(undefined, ({ now, key, maxAge }) => ({
      kind: ProposalKind.Insert,
      deadline: now + (key === 1 ? 5 : 0),
      expires: now + maxAge
    }));
    const first = new Status({ entityId: 1, text: 'one' });
    const second = new Status({ entityId: 2, text: 'two' });
    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementationOnce((...args) => {
      const result = submit(...args);

      expect(tracker.submitDelivery(second)).toBe(DeliveryStatus.Stored);

      return result;
    });
    tracker.submitDelivery(first);
    await vi.advanceTimersByTimeAsync(6);
    expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
      { body: encodeBody(first) },
      { body: encodeBody(second) }
    ]);
    expect(timers.delays.slice(0, 3)).toEqual([5, 95, 0]);
  });

  it('should process a deadline created by selection', async () => {
    const { driver, tracker, transport, timers } = await createSchedule();

    transport.registerStrategy(new Sequence());
    tracker.bindDelivery(Location, Sequence, 80);
    for (const entityId of [1, 2]) tracker.submitDelivery(new Location({ x: 0, y: 0, entityId }));
    await settle();
    expect(driver.take()).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(0);
    expect(driver.take()).toHaveLength(1);
    expect(timers.delays).toEqual([0]);
  });

  it('should rotate ready strategies after a stale deadline', async () => {
    const { driver, tracker, transport, timers } = await createSchedule(40);
    const stale = new FirstValue();
    const status = new Status({ entityId: 1, text: 'one' });
    const location = new Location({ x: 0, y: 0, entityId: 2 });

    Object.defineProperty(stale, 'deadline', { value: 5 });
    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    transport.registerStrategy(stale);
    tracker.bindDelivery(Location, FirstValue, 80);
    tracker.submitDelivery(status);
    tracker.submitDelivery(location);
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

  it('should poll through a non notifying writable transition', async () => {
    const { driver, tracker, timers } = await createSchedule();
    const writable = vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(true);

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(false);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'one' }));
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
});
