import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { NO_CONNECTION } from '../../src/const.js';
import { ErrorCode, FrameKind } from '../../src/definition.generated.js';
import { ChannelError, Role } from '../../src/index.js';
import * as provider from '../calculator.provider.generated.js';
import {
  ack,
  CONNECTION,
  createConnectedClient,
  createProgress,
  createProvider,
  HEALTH_CHECK,
  MemoryDriver,
  NO_CHECKS,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { encodeBody, type TestFrame } from '../support/frames.js';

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

async function createStalledProvider(capacity: number) {
  const driver = new StalledDriver();
  const calculator = new provider.CalculatorChannel(driver, NO_CHECKS);

  await settle();
  driver.take();
  driver.queuedBytes = MAX_BUFFERED_BYTES - capacity;

  return { driver, calculator };
}

function progressFrame(index: number): TestFrame {
  return {
    kind: FrameKind.Message,
    typeId: provider.Progress.id,
    id: undefined,
    body: encodeBody(createProgress(`notification ${index}`))
  };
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
    expect(takeFrames(driver)).toEqual([ack(), progressFrame(0)]);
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
      ...[...indexes, 11].map((index) => progressFrame(index))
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

    expect(takeFrames(driver)).toEqual([ack(), progressFrame(0), progressFrame(1)]);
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
    expect(takeFrames(driver)).toEqual([ack(), progressFrame(1)]);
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
