import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '../../src/definition.generated.js';
import { Role } from '../../src/index.js';
import * as client from '../calculator.client.generated.js';
import { Phase } from '../calculator.provider.generated.js';
import * as provider from '../calculator.provider.generated.js';
import {
  CONNECTION,
  createConnectedClient,
  Delayer,
  Logger,
  MemoryLink,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { writeToHex, type TestFrame } from '../support/frames.js';
import { addResponse, createNotificationSequence } from '../support/ordering.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('response ordering', () => {
  it('should deliver a response after two thousand earlier notifications', async () => {
    const { driver, user } = await createConnectedClient();
    const receivedPhases: string[] = [];

    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          receivedPhases.push(message.phase.toString());
        }
      })()
    );

    const response = user.send(new client.Add({ a: 1n, b: 2n }));
    let handledCountAtSettlement = -1;

    void response.then(() => (handledCountAtSettlement = receivedPhases.length));
    driver.deliver(Role.Client, CONNECTION, ...createNotificationSequence(2000, addResponse()));

    await settle();
    expect(handledCountAtSettlement).toBe(-1);
    await expect(response).resolves.toBe(3n);
    expect(handledCountAtSettlement).toBe(2000);
  });

  it('should keep response order when notification handlers exceed a cycle', async () => {
    const { driver, user } = await createConnectedClient();
    const receivedMessages: client.Progress[] = [];
    let now = 0;

    vi.spyOn(driver, 'getTime').mockImplementation(() => now);
    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          receivedMessages.push(message);
          now += 2;
        }
      })()
    );

    const response = user.send(new client.Add({ a: 1n, b: 2n }));
    let handledCountAtSettlement = -1;

    void response.then(() => (handledCountAtSettlement = receivedMessages.length));
    driver.deliver(Role.Client, CONNECTION, ...createNotificationSequence(2000, addResponse()));

    await settle();
    expect(receivedMessages).toHaveLength(1);
    expect(handledCountAtSettlement).toBe(-1);
    await expect(response).resolves.toBe(3n);
    expect(handledCountAtSettlement).toBe(2000);
  });

  it('should deliver a response with an empty queue in the same read', async () => {
    const { driver, user } = await createConnectedClient();
    const deferSpy = vi.spyOn(driver, 'defer');
    const response = user.send(new client.Add({ a: 1n, b: 2n }));
    let settlement = false;

    void response.then(() => (settlement = true));
    deferSpy.mockClear();
    driver.deliver(Role.Client, CONNECTION, addResponse());

    expect(deferSpy).not.toHaveBeenCalled();
    await settle();
    expect(settlement).toBe(true);
    await expect(response).resolves.toBe(3n);
  });

  it('should neither time out nor cancel a received response waiting for earlier work', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });

    const { driver, user } = await createConnectedClient();
    const receivedMessages: client.Progress[] = [];
    const controller = new AbortController();

    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          receivedMessages.push(message);
        }
      })()
    );

    const response = user.send(new client.Add({ a: 1n, b: 2n }), { signal: controller.signal });

    driver.deliver(Role.Client, CONNECTION, ...createNotificationSequence(1025, addResponse()));
    vi.advanceTimersByTime(2000);
    controller.abort();

    await expect(response).resolves.toBe(3n);
    expect(receivedMessages).toHaveLength(1025);
  });

  it("should deliver a streamed response's items after earlier notifications", async () => {
    const { driver, user } = await createConnectedClient();
    const receivedMessages: client.Progress[] = [];

    user.use(
      new (class extends client.UserRouter {
        override handleProgress(message: client.Progress): void {
          receivedMessages.push(message);
        }
      })()
    );

    const stream = user.send(new client.Count({ to: 100 }));
    const start: TestFrame = {
      kind: FrameKind.ResponseStart,
      id: 0,
      body: writeToHex((writer) => provider.Count.writeResponseStart(writer, provider.Phase.Active))
    };
    const items = Array.from({ length: 100 }, (_, index): TestFrame => ({
      kind: FrameKind.ResponseItem,
      id: 0,
      body: writeToHex((writer) => provider.Count.writeResponseItem(writer, index + 1))
    }));
    const end: TestFrame = {
      kind: FrameKind.ResponseEnd,
      id: 0,
      body: writeToHex((writer) => provider.Count.writeResponseEnd(writer, 100n))
    };

    driver.deliver(Role.Client, CONNECTION, ...createNotificationSequence(1025, start, ...items, end));

    await expect(stream.start()).resolves.toBe(client.Phase.Active);

    let handledCountAtRead = -1;
    const next = stream.next().then((result) => {
      handledCountAtRead = receivedMessages.length;

      return result;
    });

    await settle();
    expect(handledCountAtRead).toBe(-1);
    await expect(next).resolves.toEqual({ done: false, value: 1 });
    expect(handledCountAtRead).toBe(1025);
    for (let value = 2; value <= items.length; value++)
      await expect(stream.next()).resolves.toEqual({ done: false, value });
    await expect(stream.end()).resolves.toBe(100n);
  });

  it('should deliver a response after a notification of another channel still in fragments', async () => {
    const link = new MemoryLink();
    const user = new client.UserChannel(link.client, NO_CHECKS);
    const logger = new Logger();
    const delayer = new Delayer();

    new provider.CalculatorChannel(link.client, NO_CHECKS).use(logger);
    new provider.CalculatorChannel(link.provider, NO_CHECKS).use(delayer);

    const logUser = new client.UserChannel(link.provider, NO_CHECKS);

    await settle();
    link.deliver();

    const response = user.send(new client.Add({ a: 1n, b: 2n }));
    let logCountAtSettlement = -1;

    void response.then(() => (logCountAtSettlement = logger.loggedTexts.length));
    await settle();
    link.deliver();
    await delayer.awaitArrival();
    logUser.send(new client.Log({ text: 'x'.repeat(300_000) }));
    delayer.delayedRequests[0]!.respond(3n);
    await settle();

    let batchCount = 0;

    while (link.deliverNext()) {
      batchCount++;
      await settle();
    }

    expect(batchCount).toBeGreaterThan(2);
    await expect(response).resolves.toBe(3n);
    expect(logCountAtSettlement).toBe(1);
  });
});
