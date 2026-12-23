import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { NO_CONNECTION } from '../../src/const.js';
import { ErrorCode, FrameKind } from '../../src/definition.generated.js';
import { ChannelError, Role } from '../../src/index.js';
import * as client from '../calculator.client.generated.js';
import * as provider from '../calculator.provider.generated.js';
import {
  ack,
  addFrame,
  Adder,
  CONNECTION,
  createConnectedClient,
  createConnectedProvider,
  createProgress,
  createProvider,
  HEALTH_CHECK,
  Logger,
  logFrame,
  MemoryDriver,
  NO_CHECKS,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { encodeBody, encodeFrame, encodeHex, type TestFrame, writeToHex } from '../support/frames.js';
import { addResponse } from '../support/ordering.js';
import { Counter, STREAM_OPTIONS, WINDOW } from '../support/streams.js';

const MAX_BUFFERED_BYTES = 16 * 1024 * 1024;
const CAPACITY_RETRY_MS = 10;

beforeEach(() => {
  zeroRandomValues();
  vi.useFakeTimers();
});

afterEach(restoreMocksAndTimers);

class StalledDriver extends MemoryDriver {
  isStalled = true;

  override send(batch: Uint8Array): void {
    super.send(batch);
    if (!this.isStalled) return;
    this.queuedBytes += batch.byteLength;
  }

  resumePeer(): void {
    this.isStalled = false;
    this.queuedBytes = 0;
  }
}

class DeferredSummer extends provider.CalculatorRouter {
  resolveSum: ((sum: bigint) => void) | undefined;

  override handleSum(): Promise<bigint> {
    return new Promise((resolve) => {
      this.resolveSum = resolve;
    });
  }
}

async function createStalledProvider(capacity: number) {
  const driver = new StalledDriver();
  const calculator = new provider.CalculatorChannel(driver, NO_CHECKS);

  await settle();
  driver.take();
  driver.queuedBytes = MAX_BUFFERED_BYTES - capacity;

  return { driver, calculator };
}

function createProgressFrame(index: number): TestFrame {
  return {
    kind: FrameKind.Message,
    typeId: provider.Progress.id,
    id: undefined,
    body: encodeBody(createProgress(`notification ${index}`))
  };
}

function createCreditFrame(count: number): TestFrame {
  return { kind: FrameKind.ResponseCredit, id: 0, count };
}

function createItemFrame(item: number): TestFrame {
  return { kind: FrameKind.ResponseItem, id: 0, body: writeToHex((writer) => writer.writeU32(item)) };
}

function createSumFrame(id: number): TestFrame {
  return { kind: FrameKind.Message, typeId: client.Sum.id, id, body: encodeBody(new client.Sum()) };
}

function createTermFrame(id: number, term: bigint): TestFrame {
  return { kind: FrameKind.MessageItem, id, body: writeToHex((writer) => client.Sum.writeMessageItem(writer, term)) };
}

function createEndFrame(id: number): TestFrame {
  return { kind: FrameKind.MessageEnd, id, body: '' };
}

function takeFrames(driver: MemoryDriver): TestFrame[] {
  return driver
    .take()
    .flatMap((batch) => batch.frames)
    .filter((frame) => frame.kind !== FrameKind.Listen);
}

async function advanceToRetry(): Promise<void> {
  await vi.advanceTimersByTimeAsync(CAPACITY_RETRY_MS);
  await settle();
}

describe('a channel over an overloaded transport', () => {
  it('should discard queued work when a new session reuses connection and exchange ids', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();
    let now = 0;

    calculator.use(logger);
    calculator.use(new Adder());
    vi.spyOn(driver, 'getTime').mockImplementation(() => now++);
    driver.deliver(Role.Provider, CONNECTION, logFrame('first'), logFrame('previous'), addFrame(0, 3n, 4n));
    expect(logger.loggedTexts).toEqual(['first']);
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    driver.deliver(Role.Provider, CONNECTION, logFrame('current'), addFrame(0, 1n, 2n));
    await vi.advanceTimersByTimeAsync(20);
    expect(logger.loggedTexts).toEqual(['first', 'current']);
    expect(takeFrames(driver)).toEqual([ack(), addResponse()]);
  });

  it('should reassemble a repeated Open independently of an active notification', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();
    const notification = encodeFrame(logFrame('in progress'));
    const handshake = encodeFrame(open());

    calculator.use(logger);
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Fragment,
      ends: false,
      bytes: encodeHex(notification.subarray(0, 5))
    });
    driver.deliver(
      Role.Provider,
      NO_CONNECTION,
      { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(handshake.subarray(0, 5)) },
      { kind: FrameKind.Fragment, ends: true, bytes: encodeHex(handshake.subarray(5)) }
    );
    await settle();
    expect(takeFrames(driver)).toEqual([ack()]);
    driver.deliver(Role.Provider, CONNECTION, {
      kind: FrameKind.Fragment,
      ends: true,
      bytes: encodeHex(notification.subarray(5))
    });
    await settle();
    expect(logger.loggedTexts).toEqual(['in progress']);
  });

  it('should ignore an oversized duplicate while the original request is pending', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, maxMessage: 64 });

    calculator.use(new Adder());
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n), {
      kind: FrameKind.Message,
      typeId: client.Add.id,
      id: 0,
      body: '00'.repeat(128)
    });
    await settle();
    expect(takeFrames(driver)).toEqual([addResponse()]);
  });

  it('should ignore oversized responses and fragments from another connection', async () => {
    const { driver, user } = await createConnectedClient({ ...NO_CHECKS, maxMessage: 64 });
    const reply = user.send(new client.Add({ a: 1n, b: 2n }));

    await settle();
    driver.take();

    const bytes = encodeFrame(createProgressFrame(0));

    driver.deliver(
      Role.Client,
      CONNECTION + 1,
      { kind: FrameKind.ResponseEnd, id: 0, body: '00'.repeat(128) },
      { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(bytes.subarray(0, 8)) }
    );
    driver.deliver(Role.Client, NO_CONNECTION, {
      kind: FrameKind.Fragment,
      ends: false,
      bytes: encodeHex(bytes.subarray(0, 8))
    });
    driver.deliver(Role.Client, CONNECTION, addResponse());
    await expect(reply).resolves.toBe(3n);
  });

  it.each([FrameKind.ResponseEnd, FrameKind.Failure] as const)(
    'should release the exchange after oversized terminal frame %s',
    async (kind) => {
      const { driver, user } = await createConnectedClient({
        ...NO_CHECKS,
        maxMessage: 64,
        limits: { pendingItems: 1 }
      });
      const message = new client.Add({ a: 1n, b: 2n });
      const frame = { kind, id: 0, code: undefined, body: '00'.repeat(128) };

      for (const fragmented of [false, true]) {
        const reply = user.send(message);

        await settle();
        expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
        if (fragmented) {
          const bytes = encodeFrame(frame);

          driver.deliver(Role.Client, CONNECTION, {
            kind: FrameKind.Fragment,
            ends: false,
            bytes: encodeHex(bytes.subarray(0, 32))
          });
          driver.deliver(Role.Client, CONNECTION, {
            kind: FrameKind.Fragment,
            ends: true,
            bytes: encodeHex(bytes.subarray(32))
          });
        } else driver.deliver(Role.Client, CONNECTION, frame);
        await expect(reply).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
      }

      const reply = user.send(message);

      await settle();
      expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
      driver.deliver(Role.Client, CONNECTION, addResponse());
      await expect(reply).resolves.toBe(3n);
    }
  );

  it('should accept a connection only once the ack can be written', async () => {
    const { driver, calculator } = await createProvider();
    const acceptedIds: number[] = [];

    calculator.subscribeAck(({ id }) => acceptedIds.push(id));
    calculator.send(createProgress('notification 0'));
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();

    const acceptedDuringOverload = [...acceptedIds];

    driver.queuedBytes = 0;
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();
    await advanceToRetry();

    expect(acceptedDuringOverload).toEqual([]);
    expect(acceptedIds).toEqual([CONNECTION]);
    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0)]);
  });

  it('should deliver the queued notifications in order after the overload', async () => {
    const { driver, calculator } = await createStalledProvider(200);
    const indexes = Array.from({ length: 10 }, (_, index) => index);

    for (const index of indexes) calculator.send(createProgress(`notification ${index}`));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    expect(() => calculator.send(createProgress('notification 10'))).toThrow(ChannelError.reject(ErrorCode.Overload));
    driver.resumePeer();
    calculator.send(createProgress('notification 11'));
    await advanceToRetry();

    expect(framesDuringOverload.length).toBeGreaterThan(1);
    expect(framesDuringOverload.length).toBeLessThan(11);
    expect([...framesDuringOverload, ...takeFrames(driver)]).toEqual([
      ack(),
      ...[...indexes, 11].map((index) => createProgressFrame(index))
    ]);
  });

  it('should send a queued request after the overload', async () => {
    const { driver, calculator } = await createStalledProvider(1);

    calculator.send(createProgress('notification 0'));

    const confirmation = calculator.send(new provider.Confirm({ question: 'continue?' }));

    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    driver.resumePeer();
    await advanceToRetry();

    const request = takeFrames(driver).at(-1);

    expect(request).toMatchObject({ kind: FrameKind.Message, typeId: provider.Confirm.id });
    calculator.close();
    await expect(confirmation).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ClosedChannel));
  });

  it('should skip a queued notification over the message limit', async () => {
    const { driver, calculator } = await createProvider({ ...NO_CHECKS, maxMessage: 1024 });

    calculator.send(createProgress('notification 0'));
    calculator.send(createProgress('x'.repeat(2048)));
    calculator.send(createProgress('notification 1'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0), createProgressFrame(1)]);
  });

  it('should discard the queued notifications with their connection', async () => {
    const { driver, calculator } = await createStalledProvider(1);

    calculator.send(createProgress('notification 0'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    driver.resumePeer();
    calculator.send(createProgress('notification 1'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([ack()]);
    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(1)]);
  });

  it('should queue messages while the response to an open is delayed', async () => {
    const { driver, calculator } = await createProvider();

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    calculator.send(createProgress('notification 0'));
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();
    calculator.send(createProgress('notification 1'));
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([ack(), createProgressFrame(0), createProgressFrame(1)]);
  });

  it('should grant the initial credit of a queued request after the overload', async () => {
    const driver = new StalledDriver();
    const user = new client.UserChannel(driver, STREAM_OPTIONS);

    await settle();
    driver.take();

    const stream = user.send(new client.Count({ to: 3 }));

    user.send(new client.Log({ text: 'log' }));
    driver.queuedBytes = MAX_BUFFERED_BYTES - 1;
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.resumePeer();
    await advanceToRetry();

    expect(framesDuringOverload).toMatchObject([{ kind: FrameKind.Message, typeId: client.Count.id, id: 0 }]);
    expect(takeFrames(driver)).toEqual([createCreditFrame(WINDOW - 1), logFrame('log')]);
    stream.cancel();
  });

  it('should replenish credit after the overload', async () => {
    const { driver, user } = await createConnectedClient(STREAM_OPTIONS);
    const stream = user.send(new client.Count({ to: WINDOW }));
    const items: number[] = [];

    await settle();
    driver.take();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(
      Role.Client,
      CONNECTION,
      ...Array.from({ length: WINDOW / 2 }, (_, index) => createItemFrame(index + 1))
    );
    while (items.length < WINDOW / 2) items.push((await stream.next()).value!);
    await settle();

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(items).toHaveLength(WINDOW / 2);
    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toContainEqual(createCreditFrame(WINDOW / 2));
  });

  it('should cancel a request after the overload', async () => {
    const { driver, user } = await createConnectedClient();
    const controller = new AbortController();
    const sum = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await settle();
    driver.take();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    controller.abort();
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = 0;
    user.send(new client.Log({ text: 'log' }));
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Cancel, id: 0 }, logFrame('log')]);
  });

  it('should reject a request after the overload', async () => {
    const { driver, calculator } = await createConnectedProvider();

    calculator.use(new Adder());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await advanceToRetry();

    const framesDuringOverload = takeFrames(driver);

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(framesDuringOverload).toEqual([]);
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Overload }]);
  });

  it('should drop the rejections above the limit of ready items', async () => {
    const { driver } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 2 } });

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    for (const id of [0, 1, 2]) {
      driver.deliver(Role.Provider, CONNECTION, addFrame(id, 1n, 2n));
      await settle();
    }

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.Failure, id: 0 },
      { kind: FrameKind.Failure, id: 1 }
    ]);
  });

  it('should send a rejection with a limit of zero ready items', async () => {
    const { driver } = await createConnectedProvider({ ...NO_CHECKS, limits: { readyItems: 0 } });

    driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Overload }]);
  });

  it('should defer credit only for streams without an end', async () => {
    const endedIds = [1, 2, 3, 4, 5];
    const { driver, calculator } = await createConnectedProvider({
      ...STREAM_OPTIONS,
      limits: { readyItems: endedIds.length }
    });

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    for (const id of endedIds) {
      driver.deliver(Role.Provider, CONNECTION, createSumFrame(id));
      await settle();
      driver.deliver(Role.Provider, CONNECTION, createTermFrame(id, 1n), createEndFrame(id));
      await settle();
      await settle();
    }

    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.MessageCredit, id: 0, count: WINDOW - 1 },
      ...endedIds.map((id) => ({ kind: FrameKind.Failure, id, code: ErrorCode.Overload }))
    ]);
  });

  it.each([
    [999, ErrorCode.Cancellation],
    [1000, ErrorCode.Timeout]
  ] as const)('should submit one rejection when a sender cancels after %i ms under overload', async (elapsed, code) => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);
    const summer = new DeferredSummer();

    calculator.use(summer);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await vi.advanceTimersByTimeAsync(elapsed);
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    summer.resolveSum!(3n);
    await vi.advanceTimersByTimeAsync(CAPACITY_RETRY_MS);
    expect(takeFrames(driver)).toEqual([]);
    driver.queuedBytes = 0;
    await advanceToRetry();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code }]);
  });

  it('should discard the deferred credit of a stream canceled by its sender', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }]);
  });

  it('should discard the deferred credit of a stream that ended without a reader', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new DeferredSummer());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.deliver(Role.Provider, CONNECTION, createEndFrame(0));
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should discard the deferred credit of a stream before its rejection', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new Counter());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.queuedBytes = 0;
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 0 });
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 0, code: ErrorCode.Cancellation }]);
  });

  it('should discard the deferred credit of a stream before its response', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);
    const summer = new DeferredSummer();

    calculator.use(summer);
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.queuedBytes = 0;
    summer.resolveSum!(3n);
    await settle();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.ResponseEnd, id: 0 }]);
  });

  it('should discard the deferred credit of a canceled response stream', async () => {
    const { driver, user } = await createConnectedClient(STREAM_OPTIONS);

    driver.queuedBytes = MAX_BUFFERED_BYTES - 1;

    const stream = user.send(new client.Count({ to: WINDOW }));

    await settle();
    driver.take();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(
      Role.Client,
      CONNECTION,
      ...Array.from({ length: WINDOW / 2 }, (_, index) => createItemFrame(index + 1))
    );

    let count = 0;

    for await (const _ of stream) if (++count === WINDOW / 2) break;
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([{ kind: FrameKind.Cancel, id: 0 }]);
  });

  it('should defer no credit for a stream that ended before its handler started', async () => {
    const { driver, calculator } = await createConnectedProvider(STREAM_OPTIONS);

    calculator.use(new DeferredSummer());
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0), createTermFrame(0, 1n), createEndFrame(0));
    await settle();
    driver.queuedBytes = 0;
    await advanceToRetry();

    expect(takeFrames(driver)).toEqual([]);
  });

  it('should grant no credit for items read after the end of their stream', async () => {
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, streamWindow: 2 });

    calculator.use(new Counter());
    driver.deliver(Role.Provider, CONNECTION, createSumFrame(0));
    await settle();
    driver.take();
    driver.deliver(Role.Provider, CONNECTION, createTermFrame(0, 1n), createTermFrame(0, 2n), createEndFrame(0));
    await vi.runAllTimersAsync();

    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.ResponseEnd, id: 0 }]);
  });

  it('should drop a ping, and complete a close', async () => {
    const { driver, user } = await createConnectedClient(HEALTH_CHECK);
    const closeReasons: ErrorCode[] = [];

    user.subscribeClose(({ reason }) => closeReasons.push(reason));
    driver.queuedBytes = MAX_BUFFERED_BYTES;

    expect(() => user.runHealthCheck()).not.toThrow();
    expect(() => user.close()).not.toThrow();
    expect(closeReasons).toEqual([ErrorCode.ClosedChannel]);
    expect(driver.take()).toEqual([]);
  });
});
