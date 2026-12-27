import { ErrorCode } from '@typeport/duplex-core';
import { DeliveryStatus, MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ChannelError } from '@typeport/duplex-transport';
import { describe, afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { restoreMocksAndTimers, zeroRandomValues } from '@typeport/duplex-test-support/harness/channel';
import { createObserver, createSender, original, originalBytes, replacement } from '../support/channel/submission.js';
import { deliveryLimits, frame, manual } from '../support/channel/tracking.js';
import { Position } from '@typeport/duplex-test-support/fixtures/tracking.client';

describe('delivery submissions', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it('should commit once after the strategy returns and reject late storage', () => {
    const { transport, sender, readGauges } = createObserver();
    const strategy = new FirstValue();
    const commit = vi.fn<(handle: symbol) => void>();
    const first = strategy.submit.bind(strategy);
    const submit = vi.spyOn(strategy, 'submit').mockImplementation((candidate) => {
      first({
        ...candidate,
        store: (publish) => {
          expect(
            candidate.store((handle) => {
              commit(handle);
              publish(handle);
            })
          ).toBeUndefined();
        }
      });
      expect(() => candidate.store(commit)).toThrow(ChannelError.createUnavailable());
      expect(commit).not.toHaveBeenCalled();
    });

    transport.registerStrategy(strategy);
    sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
    expect(sender.submit(original)).toBe(DeliveryStatus.Stored);
    expect(commit).toHaveBeenCalledExactlyOnceWith(expect.any(Symbol));
    expect(() => submit.mock.calls[0]![0].store(commit)).toThrow(ChannelError.createUnavailable());
    expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
    expect(sender.invalidate(Position, original.entityId)).toBe(true);
    expect(readGauges().pendingStrategyBytes).toBe(0);
  });

  it.each(['throw', 'invalidate', 'disconnect'])(
    'should abort a replacement interrupted during commit %s',
    (action) => {
      const { driver, snapshots, sender, readGauges } = createSender();
      const submit = snapshots.submit.bind(snapshots);
      const failure = new Error('commit failed');
      const interrupt = vi.fn(() => {
        if (action === 'throw') throw failure;
        if (action === 'invalidate') sender.invalidate(Position, original.entityId);
        else driver.disconnect();
      });

      sender.submit(original);
      vi.spyOn(snapshots, 'submit').mockImplementationOnce((candidate) => {
        submit({ ...candidate, store: (_, previous) => candidate.store(interrupt, previous) });
      });
      expect(() => sender.submit(replacement)).toThrow(action === 'throw' ? failure : ChannelError.createUnavailable());
      expect(interrupt).toHaveBeenCalledOnce();

      const bytes = action === 'throw' ? originalBytes : 0;

      expect(readGauges().pendingStrategyBytes).toBe(bytes);
      expect(snapshots.getStats()).toMatchObject({ pendingBytes: bytes, replaced: 0 });
      if (action === 'throw') expect(sender.invalidate(Position, original.entityId)).toBe(true);
      expect(readGauges().pendingStrategyBytes).toBe(0);
    }
  );

  it('should reject the old store signature at runtime', () => {
    const { transport, sender, readGauges } = createObserver();
    const strategy = new FirstValue();

    transport.registerStrategy(strategy);
    sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
    vi.spyOn(strategy, 'submit').mockImplementationOnce((candidate) => {
      // @ts-expect-error A JavaScript strategy can still call the old API.
      candidate.store();
    });
    expect(() => sender.submit(original)).toThrow('DeliverySubmission.store requires a commit callback');
    expect(readGauges().pendingStrategyBytes).toBe(0);
  });

  it('should accept a new submission after the final capacity check refuses one', () => {
    const { driver, scheduler, transport, sender, readGauges } = createObserver();
    const strategy = new FirstValue();

    transport.registerStrategy(strategy);
    sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
    vi.spyOn(driver, 'getQueuedBytes')
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(MAX_BUFFERED_BYTES);
    expect(() => sender.submit(replacement)).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
    expect(readGauges().pendingStrategyBytes).toBe(0);
    expect(strategy.isReady).toBe(false);
    expect(sender.submit(original)).toBe(DeliveryStatus.Stored);
    scheduler.drainDeferred();
    expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
    expect(strategy.getStats()).toBe(1);
  });

  it.each(['throw', 'overload'])('should discard a custom strategy submission after store %s', (failure) => {
    const { driver, scheduler, transport, sender, readGauges } = createObserver();
    const strategy = new FirstValue();
    const commit = vi.fn();

    transport.registerStrategy(strategy);
    sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
    vi.spyOn(strategy, 'submit').mockImplementationOnce((candidate) => {
      candidate.store(commit);
      if (failure === 'throw') throw new Error('submission failed');
      driver.queuedBytes = MAX_BUFFERED_BYTES;
    });
    expect(() => sender.submit(replacement)).toThrow(
      failure === 'throw' ? 'submission failed' : expect.objectContaining({ code: ErrorCode.Overload })
    );
    expect(commit).not.toHaveBeenCalled();
    expect(readGauges().pendingStrategyBytes).toBe(0);
    driver.queuedBytes = 0;
    driver.resumeWrites();
    expect(sender.submit(original)).toBe(DeliveryStatus.Stored);
    scheduler.drainDeferred();
    expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
    expect(readGauges().pendingStrategyBytes).toBe(0);
  });

  it('should flush only the previous value when capacity changes after store', () => {
    const { driver, scheduler, snapshots, sender, readGauges } = createSender();

    sender.submit(original);
    sender.flush();

    const before = snapshots.getStats();

    expect(before.pendingBytes).toBe(originalBytes);
    vi.spyOn(driver, 'getQueuedBytes')
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(MAX_BUFFERED_BYTES);
    expect(() => sender.submit(replacement)).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
    expect(snapshots.getStats()).toEqual(before);
    expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
    scheduler.drainDeferred();
    expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
    expect(readGauges().pendingStrategyBytes).toBe(0);
    expect(snapshots.getStats()).toMatchObject({ pendingKeys: 0, pendingBytes: 0, committed: 1 });
  });

  it('should preserve the previous handle when a strategy throws after store', () => {
    const { snapshots, sender, readGauges } = createSender();

    sender.submit(original);

    const before = snapshots.getStats();
    const submit = snapshots.submit.bind(snapshots);

    vi.spyOn(snapshots, 'submit').mockImplementationOnce((candidate) => {
      submit(candidate);
      throw new Error('submission failed');
    });
    expect(() => sender.submit(replacement)).toThrow('submission failed');
    expect(snapshots.getStats()).toEqual(before);
    expect(readGauges().pendingStrategyBytes).toBe(before.pendingBytes);
    expect(sender.invalidate(Position, original.entityId)).toBe(true);
    expect(readGauges().pendingStrategyBytes).toBe(0);
  });

  it.each(['invalidate', 'expire', 'disconnect'] as const)(
    'should discard a replacement if the capacity check removes the key %s',
    (operation) => {
      const { driver, scheduler, snapshots, sender, readGauges } = createSender();
      let invalidated = false;

      sender.submit(original);
      vi.spyOn(driver, 'getQueuedBytes')
        .mockReturnValueOnce(0)
        .mockReturnValueOnce(0)
        .mockImplementationOnce(() => {
          if (operation === 'invalidate') invalidated = sender.invalidate(Position, original.entityId);
          else if (operation === 'expire') scheduler.advanceTime(manual.maxAge);
          else driver.disconnect();

          return 0;
        });
      expect(() => sender.submit(replacement)).toThrow();
      expect(invalidated).toBe(operation === 'invalidate');
      expect(readGauges().pendingStrategyBytes).toBe(0);
      expect(snapshots.getStats()).toMatchObject({ pendingKeys: 0, pendingBytes: 0, replaced: 0 });
      expect(scheduler.timerCount).toBe(0);
    }
  );

  it.each([7, 8])('should preserve a nested insert during the final capacity check for key %i', (entityId) => {
    const { driver, snapshots, sender, readGauges } = createSender();
    const nested = new Position({ entityId, text: original.text });
    let inserted = false;

    vi.spyOn(driver, 'getQueuedBytes')
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(0)
      .mockImplementationOnce(() => {
        inserted = sender.submit(nested) === DeliveryStatus.Stored;

        return 0;
      });
    expect(() => sender.submit(replacement)).toThrow();
    expect(inserted).toBe(true);
    expect(snapshots.getStats()).toMatchObject({ pendingKeys: 1, pendingBytes: originalBytes, replaced: 0 });
    expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
    expect(sender.invalidate(Position, nested.entityId)).toBe(true);
    expect(readGauges().pendingStrategyBytes).toBe(0);
  });
});
