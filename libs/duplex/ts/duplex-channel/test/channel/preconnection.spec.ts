import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError, ChannelErrorKind, Transport } from '@typeport/duplex-transport';

import { BinaryPayloadCodec } from '../../src/index.js';
import { Add, Log, UserChannel } from '../calculator.client.generated.js';
import { CalculatorChannel } from '../calculator.provider.generated.js';
import { CallbackCodec } from '../support/callback-codec.js';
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
} from '../support/channel.js';
import { takeFrames } from '../support/channel/frames.js';
import { PEER_CLOSE } from '../support/connection/lifecycle.js';
import { encodeBody } from '../support/frames.js';
import { startTransport } from '../support/transport.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe.each([
  { action: 'close', code: ErrorCode.ClosedChannel },
  { action: 'dispose', code: ErrorCode.ClosedChannel },
  { action: 'disconnect', code: ErrorCode.ConnectionLoss }
])('during preconnection encoding ($action)', ({ action, code }) => {
  it.each(['notification', 'request'])('should_preserve_the_channel_end_for_a_%s', async (kind) => {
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

it('should_preserve_the_next_queue_when_the_codec_opens_and_ends_a_session', async () => {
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

it('should_reserve_capacity_until_the_codec_cancels_the_queued_request', async () => {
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

it('should_propagate_a_codec_error_even_if_the_codec_closed_the_channel', () => {
  const codec = new CallbackCodec();
  const user = new UserChannel(startTransport(new MemoryDriver()), { ...NO_CHECKS, codec });
  const failure = ChannelError.createUnavailable();

  codec.interrupt = () => {
    user.close();
    throw failure;
  };

  expect(() => user.send(new Log({ text: 'old' }))).toThrow(expect.toSatisfy((error: unknown) => error === failure));
});
