import { DeliveryStatus, Selection } from '@typeport/duplex-strategy';
import { SnapshotStrategy, snapshot } from '@typeport/duplex-strategy-snapshot';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, afterEach, beforeEach, expect, inject, it, vi } from 'vitest';

import { Bundle, Submission, Transport } from '@typeport/duplex-transport';
import { Capabilities, Role } from '@typeport/duplex-core';
import { Event, Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { Location, Notice, Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { createObserver, createTracker } from '@typeport/duplex-test-support/harness/tracking';
import { FrameKind } from '@typeport/duplex-core/wire';
import { createLocation, deliveryLimits as limits, frame, manual } from '../support/channel/tracking.js';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { createProgress } from '../support/validation.js';
import {
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';

describe('frame delivery', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should wait for a change after an empty selection', async () => {
    const { driver, transport, tracker } = await createTracker();
    const first = new FirstValue();
    const select = vi.spyOn(first, 'select').mockImplementationOnce(() => {});

    transport.registerStrategy(first);
    tracker.bindDelivery(Location, FirstValue, 80);
    tracker.submitDelivery(new Location({ x: 0, y: 0, entityId: 1 }));
    await settle();
    await settle();
    expect(select).toHaveBeenCalledTimes(1);
    expect(driver.take()).toHaveLength(0);
    tracker.flushDelivery();
    await transport.drain();
    expect(first.getStats()).toBe(1);
  });

  it('should rotate registered delivery strategies', async () => {
    const { driver, transport, tracker } = await createTracker();

    transport.registerStrategy(new FirstValue());
    transport.registerStrategy(new SnapshotStrategy(limits));
    tracker.bindDelivery(Location, FirstValue, 80);
    tracker.bindDelivery(Status, SnapshotStrategy, manual);
    expect(() => tracker.bindDelivery(Location, SnapshotStrategy, manual)).toThrow();

    const location = createLocation();

    tracker.submitDelivery(location);
    expect(() => tracker.submitDelivery(location)).toThrow();
    tracker.submitDelivery(new Status({ text: 'first', entityId: 2 }));
    tracker.submitDelivery(new Status({ text: 'second', entityId: 2 }));
    tracker.flushDelivery();
    await settle();

    const frames = driver.take().flatMap((batch) => batch.frames);

    expect(frames.map((frame) => frame.kind === FrameKind.Message && frame.typeId)).toEqual([Location.id, Status.id]);
    expect(transport.getDeliveryStats(FirstValue)).toBe(1);
    expect(transport.getDeliveryStats(SnapshotStrategy)?.replaced).toBe(1);
  });

  it('should reject foreign handles and expire selection callbacks', async () => {
    const { driver, transport, tracker } = await createTracker();
    const first = new FirstValue();
    const snapshots = new SnapshotStrategy(limits);
    const select = vi.spyOn(first, 'select');
    const original = first.submit.bind(first);
    let handle: symbol;

    vi.spyOn(first, 'submit').mockImplementation((submission) => {
      original({
        ...submission,
        store: (commit, previous) =>
          submission.store((id) => {
            handle = id;
            commit(id);
          }, previous)
      });
    });
    transport.registerStrategy(first);
    transport.registerStrategy(snapshots);
    tracker.bindDelivery(Location, FirstValue, 80);
    tracker.bindDelivery(Status, SnapshotStrategy, manual);

    const location = createLocation();

    tracker.submitDelivery(location);
    vi.spyOn(snapshots, 'submit').mockImplementationOnce((submission) => {
      submission.store(() => {}, handle);
    });
    expect(() => tracker.submitDelivery(new Status({ text: 'foreign', entityId: 1 }))).toThrow();
    await settle();

    const include: (id: symbol) => Selection = select.mock.calls[0]![0];

    tracker.submitDelivery(location);
    expect(include(handle!)).toBe(Selection.Full);
    await settle();
    expect(first.getStats()).toBe(2);
    expect(driver.take().flatMap((batch) => batch.frames)).toHaveLength(2);
  });

  it('should limit updates per delivery turn', async () => {
    const { driver, transport, tracker } = await createTracker();
    const limits = { keys: 1025, bytes: 65536, updateBytes: 80 };

    transport.registerStrategy(new SnapshotStrategy(limits));
    transport.registerStrategy(new FirstValue());
    tracker.bindDelivery(Status, SnapshotStrategy, { limits, maxAge: 100 });
    tracker.bindDelivery(Location, FirstValue, 80);
    for (let entityId = 0; entityId < 1025; entityId++) tracker.submitDelivery(new Status({ text: 'a', entityId }));
    tracker.submitDelivery(new Location({ x: 0, y: 0, entityId: 1 }));
    tracker.flushDelivery();
    await transport.drain();

    const frames = driver.take().flatMap((batch) => batch.frames);

    expect(frames).toHaveLength(1026);
    expect(frames[1024]).toMatchObject({ typeId: Location.id });
    expect(frames[1025]).toMatchObject({ typeId: Status.id });
  });

  it('should reject snapshot bindings for older peers', async () => {
    const { driver, transport, tracker } = await createTracker(0);

    transport.registerStrategy(new SnapshotStrategy(limits));
    expect(tracker.connection).toBeDefined();
    expect(() => tracker.bindDelivery(Status, SnapshotStrategy, manual)).toThrow();
    expect(tracker.invalidateDelivery(Status, 1)).toBe(false);
    tracker.sendPrompt(new Notice({ text: 'ready' }));
    expect(driver.take()).toHaveLength(1);
  });

  it('should reject snapshot delivery without a notification key', async () => {
    const { transport, observer } = await createObserver();

    transport.registerStrategy(new SnapshotStrategy(limits));
    // @ts-expect-error Ordered notifications do not declare a key.
    expect(() => observer.bindDelivery(Event, SnapshotStrategy, manual)).toThrow();
    // @ts-expect-error The JavaScript entry point also checks the descriptor.
    expect(() => observer.submitDelivery(new Event({ text: 'event' }))).toThrow();
  });

  it('should match the delivery trace', async () => {
    type Pair = [number, number];
    interface Turn {
      submissions: Pair[];
      prompt?: number;
      flush?: boolean;
      afterFlush?: Pair[];
      expected: number[];
    }

    const turns = JSON.parse(readFileSync(join(inject('tests'), 'fixtures/delivery.json'), 'utf8')) as Turn[];
    const { driver, transport, observer } = await createObserver();
    const messages = new Map<number, Position | Event>();
    const submit = ([entityId, value]: Pair) => {
      const update = new Position({ entityId, text: String(value) });

      messages.set(value, update);
      observer.submitDelivery(update);
    };

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    for (const turn of turns) {
      turn.submissions.forEach(submit);
      if (turn.prompt !== undefined) {
        const event = new Event({ text: String(turn.prompt) });

        messages.set(turn.prompt, event);
        observer.sendPrompt(event);
      }

      if (turn.flush) observer.flushDelivery();
      turn.afterFlush?.forEach(submit);
      await settle();
      expect(driver.take().flatMap((batch) => batch.frames)).toEqual(
        turn.expected.map((value) => frame(messages.get(value)!))
      );
    }
  });

  it('should reject snapshot registration on a nonpersistent driver', () => {
    const driver = new MemoryDriver();

    Object.defineProperty(driver, 'capabilities', { value: Capabilities.CLIENT, configurable: true });

    const owner = Transport.prepare(driver);

    Object.defineProperty(driver, 'capabilities', { value: Capabilities.ALL });
    expect(() => owner.transport.registerStrategy(new SnapshotStrategy(limits))).toThrow();
    owner.dispose();
  });

  it('should complete drain when a submission expires the last eligible key', async () => {
    const { driver, transport, scheduler, observer } = await createObserver();
    let now = 0;

    scheduler.getTime = () => now;
    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    observer.submitDelivery(new Position({ entityId: 1, text: 'one' }));
    vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(false);
    observer.flushDelivery();

    const drainCallback = vi.fn();
    const drain = transport.drain().then(drainCallback);

    await settle();
    expect(drainCallback).not.toHaveBeenCalled();
    now += manual.maxAge;
    expect(observer.submitDelivery(new Position({ entityId: 1, text: 'two' }))).toBe(DeliveryStatus.Stored);
    await settle();
    expect(drainCallback).toHaveBeenCalledOnce();
    await drain;
    expect(transport.getDeliveryStats(SnapshotStrategy)).toMatchObject({ expired: 1, pendingKeys: 1 });
  });

  it('should retain the previous snapshot on validation failure', async () => {
    const { driver, transport, tracker } = await createTracker();

    transport.registerStrategy(new SnapshotStrategy(limits));
    tracker.bindDelivery(Status, SnapshotStrategy, manual);
    tracker.submitDelivery(new Status({ entityId: 1, text: 'add' }));

    const before = transport.getDeliveryStats(SnapshotStrategy);

    expect(() => tracker.submitDelivery(new Status({ entityId: 1, text: '' }))).toThrow();
    expect(transport.getDeliveryStats(SnapshotStrategy)).toEqual(before);
  });

  it('should replace only pending snapshots and preserve the flush boundary', async () => {
    const { driver, transport, observer } = await createObserver();
    const submit = (key: number, text: string) => observer.submitDelivery(new Position({ entityId: key, text }));

    expect(() => observer.bindDelivery(Position, SnapshotStrategy, manual)).toThrow();
    transport.registerStrategy(new SnapshotStrategy(limits));
    expect(() => transport.registerStrategy(new SnapshotStrategy(limits))).toThrow();
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    expect(submit(1, 'a')).toBe(DeliveryStatus.Stored);
    submit(2, 'b');
    observer.flushDelivery();
    driver.queuedBytes = 16 << 20;
    await settle();
    expect(driver.take()).toHaveLength(0);
    expect(submit(1, 'c')).toBe(DeliveryStatus.Replaced);
    driver.queuedBytes = 0;
    expect(() => submit(1, 'x'.repeat(90))).toThrow();
    submit(3, 'd');
    expect(() => submit(4, 'e')).toThrow();
    driver.resumeWrites();
    await settle();

    const frames = driver.take()[0]!.frames;

    expect(frames).toEqual([
      frame(new Position({ entityId: 1, text: 'c' })),
      frame(new Position({ entityId: 2, text: 'b' }))
    ]);
    expect(observer.invalidateDelivery(Position, 3)).toBe(true);
    expect(transport.getDeliveryStats(SnapshotStrategy)).toEqual({
      pendingKeys: 0,
      pendingBytes: 0,
      committed: 2,
      replaced: 1,
      invalidated: 1,
      expired: 0
    });
  });

  it('should complete drain when the last eligible key is invalidated', async () => {
    const { driver, transport, observer } = await createObserver();

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    observer.submitDelivery(new Position({ entityId: 1, text: 'a' }));
    await transport.drain();
    driver.queuedBytes = 16 << 20;
    observer.flushDelivery();
    await settle();

    const drainCallback = vi.fn();
    const drain = transport.drain().then(drainCallback);

    await settle();
    expect(drainCallback).not.toHaveBeenCalled();
    expect(observer.invalidateDelivery(Position, 1)).toBe(true);
    await settle();
    expect(drainCallback).toHaveBeenCalledOnce();
    await drain;
  });

  it('should expire blocked snapshots independently of periodic delivery', async () => {
    const { driver, transport, observer } = await createObserver();

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, { ...manual, interval: 40 });
    observer.submitDelivery(new Position({ entityId: 1, text: 'one' }));
    vi.advanceTimersByTime(30);
    observer.submitDelivery(new Position({ entityId: 1, text: 'two' }));
    vi.advanceTimersByTime(10);
    await settle();
    expect(driver.take()).toHaveLength(1);
    observer.submitDelivery(new Position({ entityId: 1, text: 'three' }));
    driver.queuedBytes = 16 << 20;
    await vi.advanceTimersByTimeAsync(100);
    expect(transport.getDeliveryStats(SnapshotStrategy)?.expired).toBe(1);
    driver.queuedBytes = (16 << 20) - 1;

    const event = new Event({ text: 'after expiry' });

    observer.sendPrompt(event);
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual([frame(event)]);
    driver.queuedBytes = 0;
    observer.submitDelivery(new Position({ entityId: 1, text: 'four' }));
    observer.close();
    expect(transport.getDeliveryStats(SnapshotStrategy)?.pendingBytes).toBe(0);
  });

  it('should reject stale replacements after nested submissions', async () => {
    const { driver, transport, observer } = await createObserver();
    const submit = (text: string) => observer.submitDelivery(new Position({ entityId: 1, text }));
    let nested = false;

    transport.registerStrategy(
      new SnapshotStrategy(limits, (update) => {
        if (update.previous && !nested) {
          nested = true;
          submit('inner');
        }

        return snapshot(update);
      })
    );
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    submit('first');
    expect(() => submit('outer')).toThrow();
    expect(transport.getDeliveryStats(SnapshotStrategy)).toMatchObject({ pendingKeys: 1, replaced: 1 });
    observer.flushDelivery();
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual([
      frame(new Position({ entityId: 1, text: 'inner' }))
    ]);
  });

  it('should schedule snapshots during ordered writes', async () => {
    const { driver, transport, observer } = await createObserver();

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);

    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      submit(batch, sequence);

      return Submission.PENDING;
    });
    observer.sendPrompt(new Event({ text: 'first' }));
    observer.send(new Event({ text: 'prior' }));
    observer.submitDelivery(new Position({ entityId: 1, text: 'update' }));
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

  it('should preserve ordering boundaries for all waiting keys', async () => {
    const { driver, transport, observer } = await createObserver();
    const message = new Event({ text: 'a'.repeat(60_000) });

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);
    vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
      driver.lastSequence = sequence;

      return Submission.PENDING;
    });
    observer.sendPrompt(new Event({ text: 'first' }));
    for (let i = 0; i < 10; i++) observer.send(message);
    for (let key = 0; key < 3; key++) observer.submitDelivery(new Position({ entityId: key, text: 'update' }));
    observer.flushDelivery();
    for (let i = 0; i < 16; i++) {
      driver.completeWrite();
      await settle();
      observer.send(message);
    }

    expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(3);
  });

  it.each([false, true])(
    'should schedule snapshots between bundles with sibling traffic %s',
    async (withProviderTraffic) => {
      const { driver, transport, observer } = await createObserver();
      const provider = new CalculatorChannel(transport, NO_CHECKS);

      driver.deliver(Role.Provider, NO_CONNECTION, open());
      await settle();
      driver.take();

      const message = new Event({ text: 'a'.repeat(100_000) });
      const send = (index: number) => observer.send(message, { bundle: Bundle.createWithKey(index % 2) });

      transport.registerStrategy(new SnapshotStrategy(limits));
      observer.bindDelivery(Position, SnapshotStrategy, manual);
      vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
        driver.lastSequence = sequence;

        return Submission.PENDING;
      });
      for (let i = 0; i < 5; i++) send(i);
      observer.submitDelivery(new Position({ entityId: 1, text: 'update' }));
      observer.flushDelivery();
      for (let i = 5; i < 55; i++) {
        for (let j = 0; j < 2; j++) {
          if (withProviderTraffic) provider.send(createProgress());
          driver.completeWrite();
          await settle();
        }

        send(i);
      }

      expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(1);
    }
  );

  it('should flush a prompt before a sibling snapshot', async () => {
    const { driver, transport, observer } = await createObserver();
    const provider = new CalculatorChannel(transport, NO_CHECKS);

    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    driver.take();

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(Position, SnapshotStrategy, manual);

    const submit = vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
      driver.lastSequence = sequence;

      return Submission.PENDING;
    });

    observer.submitDelivery(new Position({ entityId: 1, text: 'update' }));
    observer.flushDelivery();
    provider.sendPrompt(createProgress());
    expect(submit).toHaveBeenCalledOnce();
    expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(0);
    driver.completeWrite();
    await settle();
    expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(1);
  });

  it('should coalesce prompt flushes', async () => {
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
});
