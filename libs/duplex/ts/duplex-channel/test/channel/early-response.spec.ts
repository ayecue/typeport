import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CONNECTION,
  createConnectedClient,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { MAX_BUFFERED_BYTES } from '../support/channel/capacity.js';
import { createAdd, earlyFrames, OPTIONS, OVERSIZED_BODY } from '../support/channel/early-response.js';
import { encodeFrame, encodeHex, writeToHex } from '@typeport/duplex-test-support/harness/frames';
import { FullBatch } from '../support/full-batch.js';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';
import { addResponse, createNotificationSequence } from '../support/order.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a response that precedes its request', () => {
  it.each(earlyFrames())('should ignore it while the request is queued ($name)', async ({ frame }) => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), OPTIONS);
    const sum = user.send(createAdd());
    const settled = vi.fn();

    sum.then(settled, settled);
    await settle();
    driver.queuedBytes = MAX_BUFFERED_BYTES;
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    driver.deliver(Role.Client, CONNECTION, frame);
    await waitForSettlement();
    expect(user.connection).toBe(CONNECTION);
    expect(settled).not.toHaveBeenCalled();

    driver.take();
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await settle();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
    driver.deliver(Role.Client, CONNECTION, addResponse());
    await expect(sum).resolves.toBe(3n);
    driver.disconnect();
  });

  it.each(earlyFrames())('should ignore it while the request is encoded ($name)', async ({ frame }) => {
    const codec = new CallbackCodec();
    const { driver, user } = await createConnectedClient({ ...OPTIONS, codec });

    codec.interrupt = () => driver.deliver(Role.Client, CONNECTION, frame);

    const sum = user.send(createAdd());

    await waitForSettlement();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([{ kind: FrameKind.Message, id: 0 }]);
    driver.deliver(Role.Client, CONNECTION, addResponse());
    await expect(sum).resolves.toBe(3n);
    driver.disconnect();
  });

  it('should ignore fragments of an oversized item', async () => {
    const codec = new CallbackCodec();
    const { driver, user } = await createConnectedClient({ ...OPTIONS, codec });
    const item = encodeFrame({ kind: FrameKind.ResponseItem, id: 0, body: OVERSIZED_BODY });

    codec.interrupt = () =>
      driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(item) });

    const sum = user.send(createAdd());

    await waitForSettlement();
    driver.deliver(Role.Client, CONNECTION, addResponse());
    await expect(sum).resolves.toBe(3n);
    driver.disconnect();
  });

  it('should still cancel a request after an oversized item', async () => {
    const { driver, user } = await createConnectedClient(OPTIONS);
    const sum = user.send(createAdd());

    await settle();
    driver.take();
    driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.ResponseItem, id: 0, body: OVERSIZED_BODY });
    await expect(sum).rejects.toEqual(ChannelError.reject(ErrorCode.Overload));
    await settle();
    expect(driver.take().flatMap(({ frames }) => frames)).toEqual([{ kind: FrameKind.Cancel, id: 0 }]);
    driver.disconnect();
  });
});

describe('a response that arrives while its request is submitted', () => {
  it.each([{ isQueued: false }, { isQueued: true }])(
    'should complete the request (queued: $isQueued)',
    async ({ isQueued }) => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver);
      const user = new client.UserChannel(transport, NO_CHECKS);
      const submit = driver.submit.bind(driver);

      await settle();
      if (!isQueued) driver.deliver(Role.Client, NO_CONNECTION, ack());

      const queuedSum = isQueued ? user.send(createAdd()) : undefined;

      FullBatch.prepare(transport, Role.Client);

      const submission = vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
        const outcome = submit(batch, sequence);

        driver.deliver(Role.Client, CONNECTION, addResponse());

        return outcome;
      });

      if (isQueued) driver.deliver(Role.Client, NO_CONNECTION, ack());

      const sum = queuedSum ?? user.send(createAdd());

      expect(submission).toHaveBeenCalled();
      await expect(sum).resolves.toBe(3n);
      driver.disconnect();
    }
  );

  it.each([{ queuedCount: 0 }, { queuedCount: 3 }])(
    'should grant credit after the first item (behind $queuedCount notifications)',
    async ({ queuedCount }) => {
      const { driver, transport, scheduler, user } = await createConnectedClient();
      let now = 0;
      const submit = driver.submit.bind(driver);
      const start = writeToHex((writer) => client.Count.writeResponseStart(writer, client.Phase.Active));
      const item = writeToHex((writer) => client.Count.writeResponseItem(writer, 1));

      // Each reading passes the deadline of a turn, so the notifications delay the item.
      vi.spyOn(scheduler, 'getTime').mockImplementation(() => (now += 100));
      FullBatch.prepare(transport, Role.Client);

      const submission = vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
        const outcome = submit(batch, sequence);

        driver.deliver(
          Role.Client,
          CONNECTION,
          ...createNotificationSequence(queuedCount),
          { kind: FrameKind.ResponseStart, id: 0, body: start },
          { kind: FrameKind.ResponseItem, id: 0, body: item }
        );

        return outcome;
      });

      const stream = user.send(new client.Count({ to: 2 }));

      expect(submission).toHaveBeenCalled();
      await expect(stream.next()).resolves.toMatchObject({ value: 1 });
      await settle();
      expect(driver.take().flatMap(({ frames }) => frames)).toContainEqual(
        expect.objectContaining({ kind: FrameKind.ResponseCredit, id: 0 })
      );
      driver.disconnect();
    }
  );
});
