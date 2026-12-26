import { ErrorCode } from '@typeport/duplex-core';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { ChannelError } from '@typeport/duplex-transport';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

import { FirstValue } from '../../../duplex-transport/test/support/first-value.js';
import { restoreMocksAndTimers, zeroRandomValues } from '../support/channel.js';
import { createObserver, createSender, original, originalBytes, replacement } from '../support/channel/offer.js';
import { deliveryLimits, frame, manual } from '../support/channel/tracking.js';
import { Position } from '../tracking.client.generated.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

it('should_commit_once_after_the_strategy_returns_and_reject_late_storage', () => {
  const { transport, sender, readGauges } = createObserver();
  const strategy = new FirstValue();
  const commit = vi.fn<(handle: symbol) => void>();
  const first = strategy.offer.bind(strategy);
  const offer = vi.spyOn(strategy, 'offer').mockImplementation((candidate) => {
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
  expect(sender.offer(original)).toBe('stored');
  expect(commit).toHaveBeenCalledExactlyOnceWith(expect.any(Symbol));
  expect(() => offer.mock.calls[0]![0].store(commit)).toThrow(ChannelError.createUnavailable());
  expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
  expect(sender.invalidate(Position, original.entityId)).toBe(true);
  expect(readGauges().pendingStrategyBytes).toBe(0);
});

it.each(['throw', 'invalidate', 'disconnect'])('should_abort_a_replacement_interrupted_during_commit_%s', (action) => {
  const { driver, snapshots, sender, readGauges } = createSender();
  const offer = snapshots.offer.bind(snapshots);
  const failure = new Error('commit failed');
  const interrupt = vi.fn(() => {
    if (action === 'throw') throw failure;
    if (action === 'invalidate') sender.invalidate(Position, original.entityId);
    else driver.disconnect();
  });

  sender.offer(original);
  vi.spyOn(snapshots, 'offer').mockImplementationOnce((candidate) => {
    offer({ ...candidate, store: (_, previous) => candidate.store(interrupt, previous) });
  });
  expect(() => sender.offer(replacement)).toThrow(action === 'throw' ? failure : ChannelError.createUnavailable());
  expect(interrupt).toHaveBeenCalledOnce();

  const bytes = action === 'throw' ? originalBytes : 0;

  expect(readGauges().pendingStrategyBytes).toBe(bytes);
  expect(snapshots.getStats()).toMatchObject({ pendingBytes: bytes, replaced: 0 });
  if (action === 'throw') expect(sender.invalidate(Position, original.entityId)).toBe(true);
  expect(readGauges().pendingStrategyBytes).toBe(0);
});

it('should_reject_the_old_store_signature_at_runtime', () => {
  const { transport, sender, readGauges } = createObserver();
  const strategy = new FirstValue();

  transport.registerStrategy(strategy);
  sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
  vi.spyOn(strategy, 'offer').mockImplementationOnce((candidate) => {
    // @ts-expect-error A JavaScript strategy can still call the old API.
    candidate.store();
  });
  expect(() => sender.offer(original)).toThrow('Offer.store requires a commit callback');
  expect(readGauges().pendingStrategyBytes).toBe(0);
});

it('should_accept_a_new_custom_offer_after_the_final_capacity_check_refuses_one', () => {
  const { driver, scheduler, transport, sender, readGauges } = createObserver();
  const strategy = new FirstValue();

  transport.registerStrategy(strategy);
  sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
  vi.spyOn(driver, 'getQueuedBytes')
    .mockReturnValueOnce(0)
    .mockReturnValueOnce(0)
    .mockReturnValueOnce(MAX_BUFFERED_BYTES);
  expect(() => sender.offer(replacement)).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
  expect(readGauges().pendingStrategyBytes).toBe(0);
  expect(strategy.isReady).toBe(false);
  expect(sender.offer(original)).toBe('stored');
  scheduler.drainDeferred();
  expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
  expect(strategy.getStats()).toBe(1);
});

it.each(['throw', 'overload'])('should_discard_a_custom_strategy_offer_after_store_%s', (failure) => {
  const { driver, scheduler, transport, sender, readGauges } = createObserver();
  const strategy = new FirstValue();
  const commit = vi.fn();

  transport.registerStrategy(strategy);
  sender.bind(Position, FirstValue, deliveryLimits.updateBytes);
  vi.spyOn(strategy, 'offer').mockImplementationOnce((candidate) => {
    candidate.store(commit);
    if (failure === 'throw') throw new Error('offer failed');
    driver.queuedBytes = MAX_BUFFERED_BYTES;
  });
  expect(() => sender.offer(replacement)).toThrow(
    failure === 'throw' ? 'offer failed' : expect.objectContaining({ code: ErrorCode.Overload })
  );
  expect(commit).not.toHaveBeenCalled();
  expect(readGauges().pendingStrategyBytes).toBe(0);
  driver.queuedBytes = 0;
  driver.resumeWrites();
  expect(sender.offer(original)).toBe('stored');
  scheduler.drainDeferred();
  expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
  expect(readGauges().pendingStrategyBytes).toBe(0);
});

it('should_flush_only_the_previous_value_when_capacity_changes_after_store', () => {
  const { driver, scheduler, snapshots, sender, readGauges } = createSender();

  sender.offer(original);
  sender.flush();

  const before = snapshots.getStats();

  expect(before.pendingBytes).toBe(originalBytes);
  vi.spyOn(driver, 'getQueuedBytes')
    .mockReturnValueOnce(0)
    .mockReturnValueOnce(0)
    .mockReturnValueOnce(MAX_BUFFERED_BYTES);
  expect(() => sender.offer(replacement)).toThrow(expect.objectContaining({ code: ErrorCode.Overload }));
  expect(snapshots.getStats()).toEqual(before);
  expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
  scheduler.drainDeferred();
  expect(driver.take().flatMap(({ frames }) => frames)).toEqual([frame(original)]);
  expect(readGauges().pendingStrategyBytes).toBe(0);
  expect(snapshots.getStats()).toMatchObject({ pendingKeys: 0, pendingBytes: 0, committed: 1 });
});

it('should_preserve_the_previous_handle_when_a_strategy_throws_after_store', () => {
  const { snapshots, sender, readGauges } = createSender();

  sender.offer(original);

  const before = snapshots.getStats();
  const offer = snapshots.offer.bind(snapshots);

  vi.spyOn(snapshots, 'offer').mockImplementationOnce((candidate) => {
    offer(candidate);
    throw new Error('offer failed');
  });
  expect(() => sender.offer(replacement)).toThrow('offer failed');
  expect(snapshots.getStats()).toEqual(before);
  expect(readGauges().pendingStrategyBytes).toBe(before.pendingBytes);
  expect(sender.invalidate(Position, original.entityId)).toBe(true);
  expect(readGauges().pendingStrategyBytes).toBe(0);
});

it.each(['invalidate', 'expire', 'disconnect'] as const)(
  'should_discard_a_replacement_if_the_capacity_check_removes_the_key_%s',
  (operation) => {
    const { driver, scheduler, snapshots, sender, readGauges } = createSender();
    let invalidated = false;

    sender.offer(original);
    vi.spyOn(driver, 'getQueuedBytes')
      .mockReturnValueOnce(0)
      .mockReturnValueOnce(0)
      .mockImplementationOnce(() => {
        if (operation === 'invalidate') invalidated = sender.invalidate(Position, original.entityId);
        else if (operation === 'expire') scheduler.advanceTime(manual.maxAge);
        else driver.disconnect();

        return 0;
      });
    expect(() => sender.offer(replacement)).toThrow();
    expect(invalidated).toBe(operation === 'invalidate');
    expect(readGauges().pendingStrategyBytes).toBe(0);
    expect(snapshots.getStats()).toMatchObject({ pendingKeys: 0, pendingBytes: 0, replaced: 0 });
    expect(scheduler.timerCount).toBe(0);
  }
);

it.each([7, 8])('should_preserve_a_nested_insert_during_the_final_capacity_check_for_key_%i', (entityId) => {
  const { driver, snapshots, sender, readGauges } = createSender();
  const nested = new Position({ entityId, text: original.text });
  let inserted = false;

  vi.spyOn(driver, 'getQueuedBytes')
    .mockReturnValueOnce(0)
    .mockReturnValueOnce(0)
    .mockImplementationOnce(() => {
      inserted = sender.offer(nested) === 'stored';

      return 0;
    });
  expect(() => sender.offer(replacement)).toThrow();
  expect(inserted).toBe(true);
  expect(snapshots.getStats()).toMatchObject({ pendingKeys: 1, pendingBytes: originalBytes, replaced: 0 });
  expect(readGauges().pendingStrategyBytes).toBe(originalBytes);
  expect(sender.invalidate(Position, nested.entityId)).toBe(true);
  expect(readGauges().pendingStrategyBytes).toBe(0);
});
