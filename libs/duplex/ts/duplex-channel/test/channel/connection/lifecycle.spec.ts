import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError, Submission } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { Add } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorRouter } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  addFrame,
  CONNECTION,
  createConnectedClient,
  createConnectedProvider,
  createProgress,
  createProvider,
  Delayer,
  logFrame,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { takeKinds } from '../../support/channel/frames.js';
import {
  countMessages,
  endAndReplaceSession,
  interruptCapacityCheck,
  PEER_CLOSE,
  recordEvents
} from '../../support/connection/lifecycle.js';
import { Echo, EchoChannel } from '../../support/echo.js';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a session that ends', () => {
  it.each([
    { mode: 'close', reason: ErrorCode.ClosedChannel },
    { mode: 'disconnect', reason: ErrorCode.ConnectionLoss }
  ])('should close during relisten ($mode)', async ({ mode, reason }) => {
    const { driver, calculator } = await createConnectedProvider();

    calculator.subscribeClose(() => {
      if (calculator.closeReason !== undefined) return;
      if (mode === 'close') calculator.close();
      else driver.disconnect();
    });

    // This listener follows the one that closes, and still sees both events in order.
    const events = recordEvents(calculator);

    driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
    await settle();
    expect(events).toEqual(['close:Denial', `close:${ErrorCode[reason]}`]);
    expect(takeKinds(driver)).toEqual([]);
    expect(driver.isOpen).toBe(false);
    await expect(calculator.closeEvent).resolves.toBe(reason);
  });

  it('should accept an open during relisten', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const events = recordEvents(calculator);
    let isFirst = true;

    calculator.subscribeClose(() => {
      if (!isFirst) return;
      isFirst = false;
      driver.deliver(Role.Provider, NO_CONNECTION, open(9));
    });
    driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
    await settle();
    expect(events).toEqual(['close:Denial', 'ack']);
    expect(takeKinds(driver)).toEqual(['Ack']);
    expect(calculator.connection).toBe(CONNECTION);
    driver.disconnect();
  });

  it.each([
    { name: 'the last deferred open', nested: undefined, entered: ['handshake', 'ack'], expected: ['Ack:10'] },
    { name: 'an open during the end event', nested: 11, entered: ['ack'], expected: ['Ack:11', 'Refuse:10'] }
  ])('should select one open after a deferred close ($name)', async ({ nested, entered, expected }) => {
    const { driver, calculator } = await createConnectedProvider();
    const events = recordEvents(calculator);

    calculator.subscribeClose(() => {
      if (nested === undefined || events.length !== 1) return;
      driver.deliver(Role.Provider, NO_CONNECTION, open(nested));
    });
    // The Close waits behind the message whose handler receives both Opens.
    calculator.use(
      new (class extends CalculatorRouter {
        override handleLog(): void {
          driver.deliver(Role.Provider, NO_CONNECTION, open(9));
          driver.deliver(Role.Provider, NO_CONNECTION, open(10));
          expect(events).toEqual([]);
        }
      })()
    );
    driver.deliver(Role.Provider, CONNECTION, logFrame('last'), PEER_CLOSE);
    await waitForSettlement();
    expect(events).toEqual(['close:Denial', ...entered]);
    expect(calculator.connection).toBe(CONNECTION);

    const replies = driver
      .take()
      .flatMap(({ frames }) => frames)
      .filter((frame) => frame.kind === FrameKind.Ack || frame.kind === FrameKind.Refuse);

    expect(replies.map((frame) => `${FrameKind[frame.kind]}:${frame.id}`)).toEqual(expected);
    driver.disconnect();
  });

  it.each([
    { name: 'the same connection ID', random: 0, queuedCount: 3 },
    { name: 'another connection ID', random: 1, queuedCount: 3 },
    { name: 'the last queued item', random: 0, queuedCount: 2 }
  ])('should stop draining after session end ($name)', async ({ random, queuedCount }) => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);
    const next = createProgress('NEXT');
    const submit = driver.submit.bind(driver);
    let isFirst = true;

    calculator.subscribeClose(() => {
      if (!isFirst) return;
      isFirst = false;
      calculator.send(next);
    });

    // Two of these fill a batch, so sending the second one reaches the driver at once.
    const HALF_BATCH = 34_000;

    for (let count = 0; count < queuedCount; count++) calculator.send(createProgress('x'.repeat(HALF_BATCH)));
    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const outcome = submit(batch, sequence);

      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);

      return outcome;
    });
    driver.deliver(Role.Provider, NO_CONNECTION, open(7));
    await settle();
    expect(events).toEqual(['close:Denial', 'handshake']);
    expect(calculator.connection).toBeUndefined();
    expect(countMessages(driver, next)).toEqual([]);

    vi.spyOn(driver, 'createRandomBytes').mockReturnValue(new Uint8Array(16).fill(random));
    driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    await settle();
    expect(events).toEqual(['close:Denial', 'handshake', 'ack']);
    expect(calculator.connection === CONNECTION).toBe(random === 0);
    expect(countMessages(driver, next)).toEqual([{ connection: calculator.connection, count: 1 }]);
    driver.disconnect();
  });

  it('should preserve the next queue when a capacity check ends the session', async () => {
    const { driver, calculator } = await createProvider();
    const next = createProgress('NEXT');
    const read = driver.getQueuedBytes.bind(driver);
    let replaced = false;

    calculator.subscribeClose(() => calculator.send(next));
    calculator.send(createProgress('OLD'));
    vi.spyOn(driver, 'getQueuedBytes').mockImplementation(() => {
      if (!replaced && calculator.connection !== undefined) {
        replaced = true;
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      }

      return read();
    });
    driver.deliver(Role.Provider, NO_CONNECTION, open(7));
    await settle();
    expect(replaced).toBe(true);
    expect(countMessages(driver, next)).toEqual([]);
    driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    await settle();
    expect(countMessages(driver, next)).toEqual([{ connection: CONNECTION, count: 1 }]);
  });

  it('should retire response credit when the first message item ends the session', async ({ onTestFinished }) => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const channel = new EchoChannel(transport);

    onTestFinished(() => driver.disconnect());
    await settle();
    driver.take();

    const { stream, response } = channel.send(new Echo());
    // The first item flushes the batch from inside the initial message credit grant.
    const write = stream.send('x'.repeat(64 * 1024));
    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const outcome = submit(batch, sequence);

      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));

      return outcome;
    });
    driver.deliver(Role.Provider, NO_CONNECTION, open(7));
    await write;
    await expect(response.end()).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.Denial));
    await waitForSettlement();
    expect(channel.connection).toBe(CONNECTION);

    const kinds = takeKinds(driver);

    expect(kinds.filter((kind) => kind === 'Ack')).toHaveLength(2);
    expect(kinds).not.toContain('ResponseCredit');

    channel.send(new Echo());
    await settle();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([
      { kind: FrameKind.Message, id: 0 },
      { kind: FrameKind.ResponseCredit, id: 0 }
    ]);
  });

  it('should reject a send whose codec ends the session', async () => {
    const codec = new CallbackCodec();
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, codec });
    const message = createProgress('OLD');

    codec.interrupt = () => {
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    };

    expect(() => calculator.send(message)).toThrow(ChannelError.createChannelEnd(ErrorCode.Denial));
    await waitForSettlement();
    // The next session has the same connection ID, and must not receive the frame.
    expect(calculator.connection).toBe(CONNECTION);
    expect(takeKinds(driver)).toEqual(['Ack']);
    calculator.send(message);
    await settle();
    expect(countMessages(driver, message)).toEqual([{ connection: CONNECTION, count: 1 }]);
    driver.disconnect();
  });

  it.each([
    { step: 'description', next: 'pending close' },
    { step: 'description', next: 'disconnect' },
    { step: 'encoding', next: 'pending close' },
    { step: 'encoding', next: 'disconnect' },
    { step: 'capacity', next: 'pending close' },
    { step: 'capacity', next: 'disconnect' }
  ])('should reject a send with the end of its own session ($step, $next)', async ({ step, next }) => {
    const codec = new CallbackCodec();
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, codec });
    const endSession = () => endAndReplaceSession(driver, next);

    if (step === 'encoding') codec.interrupt = endSession;
    if (step === 'capacity') interruptCapacityCheck(driver, endSession);

    expect(() =>
      calculator.send(createProgress('OLD'), {
        get bundle() {
          if (step === 'description') endSession();

          return { key: 5 };
        }
      })
    ).toThrow(ChannelError.createChannelEnd(ErrorCode.Denial));
    await waitForSettlement();
    expect(takeKinds(driver)).not.toContain('Message');
    driver.disconnect();
  });

  it.each([
    { operation: 'send', next: 'pending close' },
    { operation: 'send', next: 'disconnect' },
    { operation: 'end', next: 'pending close' },
    { operation: 'end', next: 'disconnect' }
  ])(
    'should reject a stream write with the end of its own session ($operation, $next)',
    async ({ operation, next }) => {
      const driver = new MemoryDriver();
      const channel = new EchoChannel(startTransport(driver));

      await settle();
      driver.deliver(Role.Provider, NO_CONNECTION, open(7));
      await settle();

      const { stream, response } = channel.send(new Echo());

      await settle();
      driver.take();
      interruptCapacityCheck(driver, () => endAndReplaceSession(driver, next));

      const error = ChannelError.createChannelEnd(ErrorCode.Denial);

      await expect(operation === 'send' ? stream.send('old') : stream.end()).rejects.toEqual(error);
      await expect(response.end()).rejects.toEqual(error);
      await waitForSettlement();
      expect(takeKinds(driver)).not.toContain(operation === 'send' ? 'MessageItem' : 'MessageEnd');
      driver.disconnect();
    }
  );

  it('should reject a nested send while encoding', async () => {
    const codec = new CallbackCodec();
    const { driver, calculator } = await createConnectedProvider({ ...NO_CHECKS, codec });
    const [outer, nested] = [createProgress('OUTER'), createProgress('NESTED')];
    const nestedSend = vi.fn(() => calculator.send(nested));

    codec.interrupt = () => expect(nestedSend).toThrow(ChannelError.reject(ErrorCode.Overload));
    calculator.send(outer);
    calculator.send(nested);
    await settle();
    expect(nestedSend).toHaveBeenCalledOnce();

    const bodies = driver.take().flatMap(({ frames }) => frames.map((frame) => 'body' in frame && frame.body));

    expect(bodies).toEqual([encodeBody(outer), encodeBody(nested)]);
    driver.disconnect();
  });

  it('should finish dispatch after disconnect during commit', async () => {
    const { driver, user } = await createConnectedClient();

    vi.spyOn(driver, 'getQueuedBytes').mockReturnValue(0);
    vi.spyOn(driver, 'submit').mockImplementation(() => {
      driver.disconnect();

      return Submission.COMPLETE;
    });

    const responses = Array.from({ length: 4000 }, (_, index) => user.send(new Add({ a: BigInt(index), b: 1n })));
    const outcomes = await Promise.allSettled(responses);

    expect(new Set(outcomes.map((outcome) => outcome.status))).toEqual(new Set(['rejected']));
    expect(user.closeReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should ignore late handler results', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const delayer = new Delayer();

    calculator.use(delayer);
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
    await waitForSettlement();
    driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
    driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 2n, 2n));
    await waitForSettlement();
    driver.take();

    const [first, second] = delayer.delayedRequests;

    // Both requests have the same connection and exchange ID.
    expect(calculator.connection).toBe(CONNECTION);
    expect(first!.signal.aborted).toBe(true);
    first!.respond(99n);
    await waitForSettlement();
    expect(takeKinds(driver)).toEqual([]);
    second!.respond(4n);
    await waitForSettlement();
    expect(takeKinds(driver)).toEqual(['ResponseEnd']);
    driver.disconnect();
  });
});
