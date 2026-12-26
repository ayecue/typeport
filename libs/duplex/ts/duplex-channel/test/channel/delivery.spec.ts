import type { Selection } from '@typeport/duplex-strategy';
import { Snapshots, snapshot } from '@typeport/duplex-strategy-snapshot';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, expect, inject, it, vi } from 'vitest';

import { Bundle, Submission, Transport } from '@typeport/duplex-transport';
import { Capabilities, Role } from '@typeport/duplex-core';
import { Event, Position } from '../tracking.client.generated.js';
import { Location, Notice, Status } from '../tracking.provider.generated.js';
import { FirstValue } from '../../../duplex-transport/test/support/first-value.js';
import { createObserver, createTracker } from '../support/tracking.js';
import { FrameKind } from '@typeport/duplex-core/wire';
import { createLocation, deliveryLimits as limits, frame, manual } from '../support/channel/tracking.js';
import { CalculatorChannel } from '../calculator.provider.generated.js';
import { createProgress } from '../support/validation.js';
import {
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

it('should_wait_for_a_change_after_an_empty_selection', async () => {
  const { driver, transport, tracker } = await createTracker();
  const first = new FirstValue();
  const select = vi.spyOn(first, 'select').mockImplementationOnce(() => {});

  transport.registerStrategy(first);
  tracker.bindDelivery(Location, FirstValue, 80);
  tracker.offerDelivery(new Location({ x: 0, y: 0, entityId: 1 }));
  await settle();
  await settle();
  expect(select).toHaveBeenCalledTimes(1);
  expect(driver.take()).toHaveLength(0);
  tracker.flushDelivery();
  await transport.drain();
  expect(first.getStats()).toBe(1);
});

it('should_rotate_registered_delivery_strategies', async () => {
  const { driver, transport, tracker } = await createTracker();

  transport.registerStrategy(new FirstValue());
  transport.registerStrategy(new Snapshots(limits));
  tracker.bindDelivery(Location, FirstValue, 80);
  tracker.bindDelivery(Status, Snapshots, manual);
  expect(() => tracker.bindDelivery(Location, Snapshots, manual)).toThrow();

  const location = createLocation();

  tracker.offerDelivery(location);
  expect(() => tracker.offerDelivery(location)).toThrow();
  tracker.offerDelivery(new Status({ text: 'first', entityId: 2 }));
  tracker.offerDelivery(new Status({ text: 'second', entityId: 2 }));
  tracker.flushDelivery();
  await settle();

  const frames = driver.take().flatMap((batch) => batch.frames);

  expect(frames.map((frame) => frame.kind === FrameKind.Message && frame.typeId)).toEqual([Location.id, Status.id]);
  expect(transport.getDeliveryStats(FirstValue)).toBe(1);
  expect(transport.getDeliveryStats(Snapshots)?.replaced).toBe(1);
});

it('should_reject_foreign_handles_and_expire_selection_callbacks', async () => {
  const { driver, transport, tracker } = await createTracker();
  const first = new FirstValue();
  const snapshots = new Snapshots(limits);
  const select = vi.spyOn(first, 'select');
  const original = first.offer.bind(first);
  let handle: symbol;

  vi.spyOn(first, 'offer').mockImplementation((offer) => {
    original({
      ...offer,
      store: (commit, previous) =>
        offer.store((id) => {
          handle = id;
          commit(id);
        }, previous)
    });
  });
  transport.registerStrategy(first);
  transport.registerStrategy(snapshots);
  tracker.bindDelivery(Location, FirstValue, 80);
  tracker.bindDelivery(Status, Snapshots, manual);

  const location = createLocation();

  tracker.offerDelivery(location);
  vi.spyOn(snapshots, 'offer').mockImplementationOnce((offer) => {
    offer.store(() => {}, handle);
  });
  expect(() => tracker.offerDelivery(new Status({ text: 'foreign', entityId: 1 }))).toThrow();
  await settle();

  const include: (id: symbol) => Selection = select.mock.calls[0]![0];

  tracker.offerDelivery(location);
  expect(include(handle!)).toBe('full');
  await settle();
  expect(first.getStats()).toBe(2);
  expect(driver.take().flatMap((batch) => batch.frames)).toHaveLength(2);
});

it('should_limit_updates_per_delivery_turn', async () => {
  const { driver, transport, tracker } = await createTracker();
  const limits = { keys: 1025, bytes: 65536, updateBytes: 80 };

  transport.registerStrategy(new Snapshots(limits));
  transport.registerStrategy(new FirstValue());
  tracker.bindDelivery(Status, Snapshots, { limits, maxAge: 100 });
  tracker.bindDelivery(Location, FirstValue, 80);
  for (let entityId = 0; entityId < 1025; entityId++) tracker.offerDelivery(new Status({ text: 'a', entityId }));
  tracker.offerDelivery(new Location({ x: 0, y: 0, entityId: 1 }));
  tracker.flushDelivery();
  await transport.drain();

  const frames = driver.take().flatMap((batch) => batch.frames);

  expect(frames).toHaveLength(1026);
  expect(frames[1024]).toMatchObject({ typeId: Location.id });
  expect(frames[1025]).toMatchObject({ typeId: Status.id });
});

it('should_reject_snapshot_bindings_for_older_peers', async () => {
  const { driver, transport, tracker } = await createTracker(0);

  transport.registerStrategy(new Snapshots(limits));
  expect(tracker.connection).toBeDefined();
  expect(() => tracker.bindDelivery(Status, Snapshots, manual)).toThrow();
  expect(tracker.invalidateDelivery(Status, 1)).toBe(false);
  tracker.sendPrompt(new Notice({ text: 'ready' }));
  expect(driver.take()).toHaveLength(1);
});

it('should_reject_snapshot_delivery_without_a_notification_key', async () => {
  const { transport, observer } = await createObserver();

  transport.registerStrategy(new Snapshots(limits));
  // @ts-expect-error Ordered notifications do not declare a key.
  expect(() => observer.bindDelivery(Event, Snapshots, manual)).toThrow();
  // @ts-expect-error The JavaScript entry point also checks the descriptor.
  expect(() => observer.offerDelivery(new Event({ text: 'event' }))).toThrow();
});

it('should_match_the_delivery_trace', async () => {
  type Pair = [number, number];
  interface Turn {
    offers: Pair[];
    prompt?: number;
    flush?: boolean;
    afterFlush?: Pair[];
    expected: number[];
  }

  const turns = JSON.parse(readFileSync(join(inject('duplex'), 'fixtures/delivery.json'), 'utf8')) as Turn[];
  const { driver, transport, observer } = await createObserver();
  const messages = new Map<number, Position | Event>();
  const offer = ([entityId, value]: Pair) => {
    const update = new Position({ entityId, text: String(value) });

    messages.set(value, update);
    observer.offerDelivery(update);
  };

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);
  for (const turn of turns) {
    turn.offers.forEach(offer);
    if (turn.prompt !== undefined) {
      const event = new Event({ text: String(turn.prompt) });

      messages.set(turn.prompt, event);
      observer.sendPrompt(event);
    }

    if (turn.flush) observer.flushDelivery();
    turn.afterFlush?.forEach(offer);
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual(
      turn.expected.map((value) => frame(messages.get(value)!))
    );
  }
});

it('should_reject_snapshot_registration_on_a_nonpersistent_driver', () => {
  const driver = new MemoryDriver();

  Object.defineProperty(driver, 'capabilities', { value: Capabilities.CLIENT, configurable: true });

  const owner = Transport.prepare(driver);

  Object.defineProperty(driver, 'capabilities', { value: Capabilities.ALL });
  expect(() => owner.transport.registerStrategy(new Snapshots(limits))).toThrow();
  owner.dispose();
});

it('should_complete_drain_when_an_offer_expires_the_last_eligible_key', async () => {
  const { driver, transport, scheduler, observer } = await createObserver();
  let now = 0;

  scheduler.getTime = () => now;
  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);
  observer.offerDelivery(new Position({ entityId: 1, text: 'one' }));
  vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(false);
  observer.flushDelivery();

  const resolved = vi.fn();
  const drain = transport.drain().then(resolved);

  await settle();
  expect(resolved).not.toHaveBeenCalled();
  now += manual.maxAge;
  expect(observer.offerDelivery(new Position({ entityId: 1, text: 'two' }))).toBe('stored');
  await settle();
  expect(resolved).toHaveBeenCalledOnce();
  await drain;
  expect(transport.getDeliveryStats(Snapshots)).toMatchObject({ expired: 1, pendingKeys: 1 });
});

it('should_retain_the_previous_snapshot_on_validation_failure', async () => {
  const { driver, transport, tracker } = await createTracker();

  transport.registerStrategy(new Snapshots(limits));
  tracker.bindDelivery(Status, Snapshots, manual);
  tracker.offerDelivery(new Status({ entityId: 1, text: 'add' }));

  const before = transport.getDeliveryStats(Snapshots);

  expect(() => tracker.offerDelivery(new Status({ entityId: 1, text: '' }))).toThrow();
  expect(transport.getDeliveryStats(Snapshots)).toEqual(before);
});

it('should_replace_only_pending_snapshots_and_preserve_the_flush_boundary', async () => {
  const { driver, transport, observer } = await createObserver();
  const offer = (key: number, text: string) => observer.offerDelivery(new Position({ entityId: key, text }));

  expect(() => observer.bindDelivery(Position, Snapshots, manual)).toThrow();
  transport.registerStrategy(new Snapshots(limits));
  expect(() => transport.registerStrategy(new Snapshots(limits))).toThrow();
  observer.bindDelivery(Position, Snapshots, manual);
  expect(offer(1, 'a')).toBe('stored');
  offer(2, 'b');
  observer.flushDelivery();
  driver.queuedBytes = 16 << 20;
  await settle();
  expect(driver.take()).toHaveLength(0);
  expect(offer(1, 'c')).toBe('replaced');
  driver.queuedBytes = 0;
  expect(() => offer(1, 'x'.repeat(90))).toThrow();
  offer(3, 'd');
  expect(() => offer(4, 'e')).toThrow();
  driver.resumeWrites();
  await settle();

  const frames = driver.take()[0]!.frames;

  expect(frames).toEqual([
    frame(new Position({ entityId: 1, text: 'c' })),
    frame(new Position({ entityId: 2, text: 'b' }))
  ]);
  expect(observer.invalidateDelivery(Position, 3)).toBe(true);
  expect(transport.getDeliveryStats(Snapshots)).toEqual({
    pendingKeys: 0,
    pendingBytes: 0,
    committed: 2,
    replaced: 1,
    invalidated: 1,
    expired: 0
  });
});

it('should_complete_drain_when_the_last_eligible_key_is_invalidated', async () => {
  const { driver, transport, observer } = await createObserver();

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);
  observer.offerDelivery(new Position({ entityId: 1, text: 'a' }));
  await transport.drain();
  driver.queuedBytes = 16 << 20;
  observer.flushDelivery();
  await settle();

  const resolved = vi.fn();
  const drain = transport.drain().then(resolved);

  await settle();
  expect(resolved).not.toHaveBeenCalled();
  expect(observer.invalidateDelivery(Position, 1)).toBe(true);
  await settle();
  expect(resolved).toHaveBeenCalledOnce();
  await drain;
});

it('should_expire_blocked_snapshots_independently_of_periodic_delivery', async () => {
  const { driver, transport, observer } = await createObserver();

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, { ...manual, interval: 40 });
  observer.offerDelivery(new Position({ entityId: 1, text: 'one' }));
  vi.advanceTimersByTime(30);
  observer.offerDelivery(new Position({ entityId: 1, text: 'two' }));
  vi.advanceTimersByTime(10);
  await settle();
  expect(driver.take()).toHaveLength(1);
  observer.offerDelivery(new Position({ entityId: 1, text: 'three' }));
  driver.queuedBytes = 16 << 20;
  await vi.advanceTimersByTimeAsync(100);
  expect(transport.getDeliveryStats(Snapshots)?.expired).toBe(1);
  driver.queuedBytes = (16 << 20) - 1;

  const event = new Event({ text: 'after expiry' });

  observer.sendPrompt(event);
  expect(driver.take().flatMap((batch) => batch.frames)).toEqual([frame(event)]);
  driver.queuedBytes = 0;
  observer.offerDelivery(new Position({ entityId: 1, text: 'four' }));
  observer.close();
  expect(transport.getDeliveryStats(Snapshots)?.pendingBytes).toBe(0);
});

it('should_reject_stale_replacements_after_nested_offers', async () => {
  const { driver, transport, observer } = await createObserver();
  const offer = (text: string) => observer.offerDelivery(new Position({ entityId: 1, text }));
  let nested = false;

  transport.registerStrategy(
    new Snapshots(limits, (update) => {
      if (update.previous && !nested) {
        nested = true;
        offer('inner');
      }

      return snapshot(update);
    })
  );
  observer.bindDelivery(Position, Snapshots, manual);
  offer('first');
  expect(() => offer('outer')).toThrow();
  expect(transport.getDeliveryStats(Snapshots)).toMatchObject({ pendingKeys: 1, replaced: 1 });
  observer.flushDelivery();
  await settle();
  expect(driver.take().flatMap((batch) => batch.frames)).toEqual([frame(new Position({ entityId: 1, text: 'inner' }))]);
});

it('should_schedule_snapshots_during_ordered_writes', async () => {
  const { driver, transport, observer } = await createObserver();

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);

  const submit = driver.submit.bind(driver);

  vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
    submit(batch, sequence);

    return Submission.PENDING;
  });
  observer.sendPrompt(new Event({ text: 'first' }));
  observer.send(new Event({ text: 'prior' }));
  observer.offerDelivery(new Position({ entityId: 1, text: 'update' }));
  observer.flushDelivery();
  await settle();
  for (let i = 0; i < 8; i++) {
    observer.send(new Event({ text: 'next' }));
    driver.completeWrite();
    await settle();
  }

  const frames = driver.take().flatMap((batch) => batch.frames);

  expect(frames.slice(0, 2)).toEqual([frame(new Event({ text: 'first' })), frame(new Event({ text: 'prior' }))]);
  expect(frames).toContainEqual(frame(new Position({ entityId: 1, text: 'update' })));
});

it('should_preserve_ordering_boundaries_for_all_waiting_keys', async () => {
  const { driver, transport, observer } = await createObserver();
  const message = new Event({ text: 'a'.repeat(60_000) });

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);
  vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
    driver.lastSequence = sequence;

    return Submission.PENDING;
  });
  observer.sendPrompt(new Event({ text: 'first' }));
  for (let i = 0; i < 10; i++) observer.send(message);
  for (let key = 0; key < 3; key++) observer.offerDelivery(new Position({ entityId: key, text: 'update' }));
  observer.flushDelivery();
  for (let i = 0; i < 16; i++) {
    driver.completeWrite();
    await settle();
    observer.send(message);
  }

  expect(transport.getDeliveryStats(Snapshots)?.committed).toBe(3);
});

it.each([false, true])('should_schedule_snapshots_between_bundles_with_sibling_traffic_%s', async (shared) => {
  const { driver, transport, observer } = await createObserver();
  const provider = new CalculatorChannel(transport, NO_CHECKS);

  driver.deliver(Role.Provider, NO_CONNECTION, open());
  await settle();
  driver.take();

  const message = new Event({ text: 'a'.repeat(100_000) });
  const send = (index: number) => observer.send(message, { bundle: Bundle.createWithKey(index % 2) });

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);
  vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
    driver.lastSequence = sequence;

    return Submission.PENDING;
  });
  for (let i = 0; i < 5; i++) send(i);
  observer.offerDelivery(new Position({ entityId: 1, text: 'update' }));
  observer.flushDelivery();
  for (let i = 5; i < 55; i++) {
    for (let j = 0; j < 2; j++) {
      if (shared) provider.send(createProgress());
      driver.completeWrite();
      await settle();
    }

    send(i);
  }

  expect(transport.getDeliveryStats(Snapshots)?.committed).toBe(1);
});

it('should_flush_a_prompt_before_a_sibling_snapshot', async () => {
  const { driver, transport, observer } = await createObserver();
  const provider = new CalculatorChannel(transport, NO_CHECKS);

  driver.deliver(Role.Provider, NO_CONNECTION, open());
  await settle();
  driver.take();

  transport.registerStrategy(new Snapshots(limits));
  observer.bindDelivery(Position, Snapshots, manual);

  const submit = vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
    driver.lastSequence = sequence;

    return Submission.PENDING;
  });

  observer.offerDelivery(new Position({ entityId: 1, text: 'update' }));
  observer.flushDelivery();
  provider.sendPrompt(createProgress());
  expect(submit).toHaveBeenCalledOnce();
  expect(transport.getDeliveryStats(Snapshots)?.committed).toBe(0);
  driver.completeWrite();
  await settle();
  expect(transport.getDeliveryStats(Snapshots)?.committed).toBe(1);
});

it('should_coalesce_prompt_flushes', async () => {
  const { driver, observer } = await createObserver();

  observer.send(new Event({ text: 'one' }));
  expect(driver.take()).toHaveLength(0);
  observer.sendPrompt(new Event({ text: 'two' }));
  observer.sendPrompt(new Event({ text: 'three' }));
  expect(driver.take()[0]!.frames).toHaveLength(2);
  await settle();
  expect(driver.take()[0]!.frames).toHaveLength(1);
  driver.queuedBytes = 16 << 20;
  expect(() => observer.sendPrompt(new Event({ text: 'four' }))).toThrow();
});
