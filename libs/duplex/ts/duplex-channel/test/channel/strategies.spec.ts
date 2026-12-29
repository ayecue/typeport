import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, afterEach, beforeEach, expect, expectTypeOf, inject, it, vi } from 'vitest';
import { ClientSnapshotBinder, SnapshotStrategy } from '@typeport/duplex-client-strategy-snapshot';
import {
  ProviderSnapshotBinder,
  SnapshotStrategy as ProviderAlgorithm
} from '@typeport/duplex-provider-strategy-snapshot';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import {
  Add,
  Calculation,
  Count,
  Log,
  Reset,
  UserChannel
} from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculationMigration1 } from '@typeport/duplex-test-support/fixtures/calculator.provider.migration';
import * as older from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as newer from '@typeport/duplex-test-support/fixtures/calculator.v2.provider';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';
import {
  ack,
  CONNECTION,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { close, strategyLimits as limits, strategyOptions as options } from '../support/channel/tracking.js';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { createObserver, createTracker, deliverTracking } from '@typeport/duplex-test-support/harness/tracking';
import * as client from '@typeport/duplex-test-support/fixtures/tracking.client';
import * as provider from '@typeport/duplex-test-support/fixtures/tracking.provider';

describe('delivery strategies', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it('should reject the wrong role and catalog before encoding', async () => {
    const { driver, transport, observer } = await createObserver();
    const tracker = new provider.TrackerChannel(transport, NO_CHECKS);

    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    transport.registerStrategy(new SnapshotStrategy(limits));
    // @ts-expect-error A provider cannot supply the client sender.
    expect(() => ClientSnapshotBinder.bind(tracker, client.Position, options)).toThrow();
    // @ts-expect-error A client cannot supply the provider sender.
    expect(() => ProviderSnapshotBinder.bind(observer, provider.Status, options)).toThrow();
    // @ts-expect-error The direction of a value must match the sender.
    expect(() => observer.send(new client.Notice({ text: 'wrong sender' }))).toThrow();
    expect(() => observer.send(new provider.Event({ text: 'foreign' }))).toThrow();
    expect(() => tracker.sendPrompt(new client.Notice({ text: 'foreign' }))).toThrow();
    expect(() => observer.getClientSender.call(tracker)).toThrow();
    expect(() => tracker.getProviderSender.call(observer)).toThrow();
    driver.disconnect();
  });

  it('should share one algorithm and preserve both directions of the trace', async () => {
    interface Turn {
      submissions: [number, number][];
      prompt?: number;
      flush?: boolean;
      afterFlush?: [number, number][];
      expected: number[];
    }

    const turns = JSON.parse(readFileSync(join(inject('tests'), 'fixtures/delivery.json'), 'utf8')) as Turn[];
    const { driver, transport, observer } = await createObserver();
    const tracker = new provider.TrackerChannel(transport, NO_CHECKS);

    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    await settle();
    driver.take();
    expect(SnapshotStrategy).toBe(ProviderAlgorithm);
    transport.registerStrategy(new SnapshotStrategy(limits));
    expect(() => transport.registerStrategy(new ProviderAlgorithm(limits))).toThrow();

    const positions = ClientSnapshotBinder.bind(observer, client.Position, options);
    const statuses = ProviderSnapshotBinder.bind(tracker, provider.Status, options);
    const expected = new Map<number, string[]>();
    const submit = ([entityId, value]: [number, number]): void => {
      const body = { entityId, text: String(value) };
      const position = new client.Position(body);
      const status = new provider.Status(body);

      positions.submit(position);
      statuses.submit(status);
      expected.set(value, [encodeBody(position), encodeBody(status)]);
    };

    for (const turn of turns) {
      turn.submissions.forEach(submit);
      if (turn.prompt !== undefined) {
        const event = new client.Event({ text: String(turn.prompt) });
        const notice = new provider.Notice({ text: event.text });

        observer.sendPrompt(event);
        tracker.sendPrompt(notice);
        expected.set(turn.prompt, [encodeBody(event), encodeBody(notice)]);
      }

      if (turn.flush) {
        positions.flush();
        statuses.flush();
      }

      turn.afterFlush?.forEach(submit);
      await transport.drain();

      const batches = driver.take();

      for (const role of [Role.Client, Role.Provider]) {
        const frames = batches.filter((batch) => batch.from === role).flatMap((batch) => batch.frames);

        expect(frames.map((frame) => 'body' in frame && frame.body)).toEqual(
          turn.expected.map((id) => expected.get(id)![role])
        );
      }
    }

    driver.disconnect();
  });

  it('should revoke a custom binding during key extraction even when ids repeat', async () => {
    const { driver, tracker, transport } = await createTracker();
    const sender = tracker.getProviderSender();
    const first = new FirstValue();

    transport.registerStrategy(first);
    sender.bind(provider.Location, FirstValue, 80);
    vi.spyOn(provider.Location, 'getSnapshotKey').mockImplementationOnce(() => {
      deliverTracking(driver, Role.Client, CONNECTION, close);
      deliverTracking(driver, Role.Client, NO_CONNECTION, open(2));
      tracker.getProviderSender().bind(provider.Location, FirstValue, 80);

      return 7;
    });
    expect(() => sender.submit(new provider.Location({ x: 1, y: 1, entityId: 7 }))).toThrow();
    await settle();
    expect(tracker.connection).toBe(sender.connection);
    expect(first.getStats()).toBe(0);
    driver.disconnect();
  });

  it('should preserve call order when the codec enqueues and delivers ack', async () => {
    const driver = new MemoryDriver();
    const codec = new CallbackCodec();
    const user = new UserChannel(startTransport(driver), { ...NO_CHECKS, codec });
    const first = new Log({ text: 'first' });
    const second = new Log({ text: 'second' });

    codec.interrupt = () => {
      user.sendPrompt(second);
      driver.deliver(Role.Client, NO_CONNECTION, ack());
    };

    user.send(first);
    await settle();

    const frames = driver
      .take()
      .flatMap((batch) => batch.frames)
      .filter((frame) => frame.kind === FrameKind.Message);

    expect(frames.map((frame) => frame.body)).toEqual([encodeBody(first), encodeBody(second)]);
    driver.disconnect();
  });

  it('should reject an unsupported queued request and skip a newer notification', async () => {
    const driver = new MemoryDriver();
    const user = new UserChannel(startTransport(driver), NO_CHECKS);
    const ackFrame = ack();

    if (ackFrame.kind !== FrameKind.Ack) throw new Error('Expected Ack');

    user.send(new Reset());

    const stream = user.sendPrompt(new Count({ to: 1 }));

    user.send(new Log({ text: 'supported' }));
    driver.deliver(Role.Client, NO_CONNECTION, {
      ...ackFrame,
      protocol: { ...Calculation.version, minor: 0 },
      fingerprint: Calculation.versions[0].fingerprint
    });
    await expect(stream.end()).rejects.toEqual(ChannelError.createUnavailable());
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([{ kind: FrameKind.Message, typeId: Log.id }]);
    driver.disconnect();
  });

  it('should discard a request cancelled inside the codec', async () => {
    const driver = new MemoryDriver();
    const codec = new CallbackCodec();
    const user = new UserChannel(startTransport(driver), { ...NO_CHECKS, codec });
    const controller = new AbortController();

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    driver.take();
    codec.interrupt = () => controller.abort();

    const response = user.send(new Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await expect(response).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    await settle();
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it('should keep a nested send from passing the capacity check of an earlier call', async () => {
    const { driver, observer } = await createObserver();
    const innerSend = vi.fn(() => observer.send(new client.Event({ text: 'nested' })));

    vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      expect(innerSend).toThrow(ChannelError.reject(ErrorCode.Overload));

      return 0;
    });
    observer.sendPrompt(new client.Event({ text: 'first' }));
    expect(innerSend).toHaveBeenCalledOnce();
    expect(driver.take().flatMap((batch) => batch.frames)).toHaveLength(1);
    driver.disconnect();
  });

  it('should reject overload before the codec without retrying either send', async () => {
    const driver = new MemoryDriver();
    const codec = new CallbackCodec();
    const user = new UserChannel(startTransport(driver), { ...NO_CHECKS, codec });

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    driver.take();
    driver.queuedBytes = 16 << 20;

    const encode = vi.spyOn(codec, 'encodeMessage');
    const add = new Add({ a: 1n, b: 2n });
    const ordinary = user.send(add);
    const prompt = user.sendPrompt(add);

    expectTypeOf(ordinary).toEqualTypeOf<Promise<bigint>>();
    expectTypeOf(prompt).toEqualTypeOf<Promise<bigint>>();
    await expect(ordinary).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    await expect(prompt).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await settle();
    expect(encode).not.toHaveBeenCalled();
    expect(driver.take()).toEqual([]);
    driver.disconnect();
  });

  it('should abandon a description if a bundle getter replaces the session', async () => {
    const { driver, tracker } = await createTracker();

    expect(() =>
      tracker.sendPrompt(new provider.Notice({ text: 'old' }), {
        get bundle() {
          deliverTracking(driver, Role.Client, CONNECTION, close);
          deliverTracking(driver, Role.Client, NO_CONNECTION, open(2));

          return { key: 5 };
        }
      })
    ).toThrow();
    await settle();
    expect(tracker.connection).toBe(CONNECTION);
    expect(
      driver
        .take()
        .flatMap((batch) => batch.frames)
        .some((frame) => frame.kind === FrameKind.Message)
    ).toBe(false);
    driver.disconnect();
  });

  it('should convert a queued reverse request once and deny keyed access on a converted session', async () => {
    const driver = new MemoryDriver();
    const migration = new (class extends CalculationMigration1 {
      override migrateAdd(message: older.Add): newer.Add {
        return new newer.Add({ terms: [message.a, message.b] });
      }
    })();
    const convert = vi.spyOn(migration, 'migrateConfirm');
    const calculator = new newer.CalculatorChannel(startTransport(driver), { ...NO_CHECKS, migrations: [migration] });
    const reply = calculator.send(new newer.Confirm({ question: 'confirm?' }));

    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    expect(convert).toHaveBeenCalledOnce();
    expect(() => calculator.getProviderSender()).toThrow();
    expect(driver.take().flatMap((batch) => batch.frames)).toContainEqual(
      expect.objectContaining({ kind: FrameKind.Message, typeId: older.Confirm.id, id: 0 })
    );
    driver.disconnect();
    await expect(reply).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ConnectionLoss));
  });
});
