import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError, ChannelErrorKind, Transport } from '@typeport/duplex-transport';

import { BinaryPayloadCodec } from '../../src/index.js';
import { Add, Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';
import {
  ack,
  CONNECTION,
  createProgress,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { takeFrames } from '../support/channel/frames.js';
import { PEER_CLOSE } from '../support/connection/lifecycle.js';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

describe('preconnection messages', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  describe.each([
    { action: 'close', code: ErrorCode.ClosedChannel },
    { action: 'dispose', code: ErrorCode.ClosedChannel },
    { action: 'disconnect', code: ErrorCode.ConnectionLoss }
  ])('during preconnection encoding ($action)', ({ action, code }) => {
    it.each(['notification', 'request'])('should preserve the channel end for a %s', async (kind) => {
      const driver = new MemoryDriver();
      const owner = Transport.prepare(driver);
      const codec = new BinaryPayloadCodec();
      const user = new UserChannel(owner.transport, { ...NO_CHECKS, codec });
      const end = { kind: ChannelErrorKind.ChannelEnd, code };

      owner.start();
      vi.spyOn(codec, 'encodeMessage').mockImplementationOnce((message, writer) => {
        if (action === 'close') user.close();
        else if (action === 'dispose') owner.dispose();
        else driver.disconnect();
        BinaryPayloadCodec.INSTANCE.encodeMessage(message, writer);
      });

      if (kind === 'notification')
        expect(() => user.send(new Log({ text: 'old' }))).toThrow(expect.objectContaining(end));
      else await expect(user.send(new Add({ a: 1n, b: 2n }))).rejects.toMatchObject(end);
      expect(user.closeReason).toBe(code);
    });
  });

  it('should preserve the next queue when the codec opens and ends a session', async () => {
    const driver = new MemoryDriver();
    const codec = new CallbackCodec();
    const calculator = new CalculatorChannel(startTransport(driver), { ...NO_CHECKS, codec });
    const next = createProgress('next');

    codec.interrupt = () => {
      driver.deliver(Role.Provider, NO_CONNECTION, open(7));
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      calculator.send(next);
    };

    expect(() => calculator.send(createProgress('old'))).toThrow(ChannelError.createChannelEnd(ErrorCode.Denial));
    driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    await settle();

    const messages = takeFrames(driver).filter((frame) => frame.kind === FrameKind.Message);

    expect(messages).toMatchObject([{ body: encodeBody(next) }]);
    driver.disconnect();
  });

  it('should reserve capacity until the codec cancels the queued request', async () => {
    const driver = new MemoryDriver();
    const codec = new CallbackCodec();
    const user = new UserChannel(startTransport(driver), {
      ...NO_CHECKS,
      codec,
      limits: { queuedItems: 1, pendingItems: 1, readyItems: 1, activeResponses: 1 }
    });
    const controller = new AbortController();
    const next = new Log({ text: 'next' });

    codec.interrupt = () => {
      expect(() => user.send(new Log({ text: 'nested' }))).toThrow(ChannelError.reject(ErrorCode.Overload));
      controller.abort();
      user.send(next);
    };

    const response = user.send(new Add({ a: 1n, b: 2n }), { signal: controller.signal });

    await expect(response).rejects.toEqual(ChannelError.reject(ErrorCode.Cancellation));
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();

    const messages = takeFrames(driver).filter((frame) => frame.kind === FrameKind.Message);

    expect(messages).toMatchObject([{ body: encodeBody(next) }]);
    driver.disconnect();
  });

  it('should propagate a codec error even if the codec closed the channel', () => {
    const codec = new CallbackCodec();
    const user = new UserChannel(startTransport(new MemoryDriver()), { ...NO_CHECKS, codec });
    const failure = ChannelError.createUnavailable();

    codec.interrupt = () => {
      user.close();
      throw failure;
    };

    expect(() => user.send(new Log({ text: 'old' }))).toThrow(expect.toSatisfy((error: unknown) => error === failure));
  });
});
