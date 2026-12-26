import { startTransport } from '../../support/transport.js';
import { BinaryWriter, type BinaryReader } from '@typeport/typecast-binary';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryPayloadCodec, ConnectionStateKind } from '../../../src/index.js';
import { ErrorCode, HandshakeValue, Role, type IHandshake } from '@typeport/duplex-core';
import { Calculation } from '../../calculator.provider.generated.js';
import * as member from '../../login.client.generated.js';
import { ServiceChannel, Session } from '../../login.provider.generated.js';
import {
  addFrame,
  Adder,
  CONNECTION,
  createProgress,
  createProvider,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '../../support/channel.js';
import { MAX_BUFFERED_BYTES } from '../../support/channel/capacity.js';
import { takeFrames, takeKinds } from '../../support/channel/frames.js';
import { deliverOpen, recordEvents } from '../../support/connection/lifecycle.js';
import { encode, writeToHex, decodeHex } from '../../support/frames.js';
import { FullBatch } from '../../support/full-batch.js';
import { Directory } from '../../support/login.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('client handshake decoding', () => {
  it.each([false, true])('should_activate_once_when_a_nested_ack_matches_the_open (%s)', async (matches) => {
    const driver = new MemoryDriver();
    const { channelId, version, versions, core } = member.Login;
    const writer = new BinaryWriter();
    const session = new member.Session({ greeting: 'hello' });

    session.write(writer);

    function acknowledge(id: number, connection: number): void {
      driver.dispatch(
        encode({
          channel: channelId,
          from: Role.Provider,
          connection: NO_CONNECTION,
          frames: [
            {
              kind: FrameKind.Ack,
              id,
              connection,
              core,
              protocol: version,
              fingerprint: versions[version.minor]!.fingerprint,
              deprecation: null,
              payload: writer.getBytes()
            }
          ]
        })
      );
    }

    let nested: (() => void) | undefined;

    class NestedAckCodec extends BinaryPayloadCodec {
      override decodeHandshake(handshake: IHandshake, kind: HandshakeValue, reader: BinaryReader): unknown {
        const value = super.decodeHandshake(handshake, kind, reader);
        const dispatch = nested;

        nested = undefined;
        dispatch?.();

        return value;
      }
    }

    const channel = new member.MemberChannel(startTransport(driver), {
      ...NO_CHECKS,
      codec: new NestedAckCodec(),
      open: new member.Credentials({ user: 'ada', token: 't0k' })
    });
    const onAck = vi.fn();

    channel.subscribeAck(onAck);
    await waitForSettlement();
    if (channel.state.kind !== ConnectionStateKind.Init) throw new Error('expected an opening channel');

    const { id } = channel.state;

    nested = () => acknowledge(matches ? id : id + 1, 42);
    acknowledge(id, CONNECTION);
    await waitForSettlement();
    expect(nested).toBeUndefined();
    expect(channel.connection).toBe(matches ? 42 : CONNECTION);
    expect(onAck).toHaveBeenCalledOnce();
    channel.close();
  });
});

describe('the acceptance of an Open', () => {
  it('should_commit_ack_before_activation', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);
    const random = vi.spyOn(driver, 'createRandomBytes').mockImplementation(() => {
      driver.queuedBytes = MAX_BUFFERED_BYTES;

      return new Uint8Array(16);
    });

    deliverOpen(driver, 7);
    deliverOpen(driver, 7);
    deliverOpen(driver, 8);
    await settle();
    expect(calculator.connection).toBeUndefined();
    expect(events).toEqual([]);
    expect(takeKinds(driver)).toEqual([]);

    driver.queuedBytes = 0;
    driver.resumeWrites();
    await settle();
    expect(calculator.connection).toBe(CONNECTION);
    expect(events).toEqual(['ack']);
    expect(random).toHaveBeenCalledOnce();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Ack, id: 7, connection: CONNECTION }]);

    deliverOpen(driver, 7);
    deliverOpen(driver, 8);
    await settle();
    expect(takeFrames(driver)).toMatchObject([
      { kind: FrameKind.Ack, id: 7 },
      { kind: FrameKind.Refuse, id: 8, reason: ErrorCode.Busy }
    ]);
    driver.disconnect();
  });

  it('should_cancel_an_ack_when_its_capacity_check_closes_the_channel', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);

    vi.spyOn(driver, 'createRandomBytes').mockImplementationOnce(() => {
      vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
        calculator.close();

        return 0;
      });

      return new Uint8Array(16);
    });
    deliverOpen(driver, 7);
    await settle();
    expect(events).toEqual(['close:ClosedChannel']);
    expect(calculator.connection).toBeUndefined();
    expect(takeKinds(driver)).not.toContain('Ack');
  });

  it('should_keep_one_attempt_during_a_nested_open', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);
    const random = vi.spyOn(driver, 'createRandomBytes').mockImplementationOnce(() => {
      deliverOpen(driver, 8);

      return new Uint8Array(16);
    });

    deliverOpen(driver, 7);
    await settle();
    expect(random).toHaveBeenCalledOnce();
    expect(events).toEqual(['ack']);
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Ack, id: 7 }]);
    driver.disconnect();
  });

  it('should_start_another_attempt_after_the_entropy_source_fails', async () => {
    const { driver, calculator } = await createProvider();

    vi.spyOn(driver, 'createRandomBytes').mockImplementationOnce(() => {
      throw new Error('no entropy');
    });
    deliverOpen(driver, 7);
    await settle();
    expect(calculator.connection).toBeUndefined();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Refuse, id: 7, reason: ErrorCode.HandlerFailure }]);
    deliverOpen(driver, 7);
    await settle();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Ack, id: 7 }]);
    driver.disconnect();
  });

  it('should_cancel_acceptance_on_disconnect', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);

    vi.spyOn(driver, 'createRandomBytes').mockImplementation(() => {
      driver.disconnect();

      return new Uint8Array(16);
    });
    deliverOpen(driver, 7);
    await settle();
    expect(calculator.closeReason).toBe(ErrorCode.ConnectionLoss);
    expect(events).toEqual(['close:ConnectionLoss']);
    expect(takeKinds(driver)).toEqual([]);
  });

  it('should_cancel_a_blocked_ack_on_close', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);

    vi.spyOn(driver, 'createRandomBytes').mockImplementation(() => {
      driver.queuedBytes = MAX_BUFFERED_BYTES;

      return new Uint8Array(16);
    });
    deliverOpen(driver, 7);
    await settle();
    calculator.close();
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await settle();
    expect(events).toEqual(['close:ClosedChannel']);
    expect(takeKinds(driver)).toEqual([]);
    expect(driver.isOpen).toBe(false);
  });

  it('should_receive_a_reply_while_submitting_ack', async () => {
    const { driver, calculator } = await createProvider();
    const submit = driver.submit.bind(driver);

    calculator.use(new Adder());
    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const outcome = submit(batch, sequence);

      driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 2n));

      return outcome;
    });
    deliverOpen(driver, 7);
    await waitForSettlement();
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Ack }, { kind: FrameKind.ResponseEnd, id: 1 }]);
    driver.disconnect();
  });

  it('should_replay_the_ack_of_an_open_repeated_while_submitting_it', async () => {
    const { driver, calculator } = await createProvider();
    const events = recordEvents(calculator);
    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      const outcome = submit(batch, sequence);

      deliverOpen(driver, 7);
      deliverOpen(driver, 8);

      return outcome;
    });
    deliverOpen(driver, 7);
    await waitForSettlement();

    const [first, second, busy] = takeFrames(driver);

    expect(first).toMatchObject({ kind: FrameKind.Ack, id: 7, connection: CONNECTION });
    expect(second).toEqual(first);
    expect(busy).toMatchObject({ kind: FrameKind.Refuse, id: 8, reason: ErrorCode.Busy });
    expect(events).toEqual(['ack']);
    driver.disconnect();
  });

  it.each(['ack', 'first message'])(
    'should_end_without_an_activation_event_after_disconnect_during_commit (%s)',
    async (mode) => {
      const { driver, transport, calculator } = await createProvider();
      const events = recordEvents(calculator);
      const submit = driver.submit.bind(driver);

      vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
        const outcome = submit(batch, sequence);

        driver.disconnect();

        return outcome;
      });
      // The frame that fills a batch is submitted within its commit instead of a later flush.
      if (mode === 'ack') FullBatch.prepare(transport, Role.Provider);
      else calculator.send(createProgress('x'.repeat(FullBatch.BYTES)));
      expect(driver.postedBatches).toHaveLength(0);
      deliverOpen(driver, 7);
      expect(calculator.closeReason).toBe(ErrorCode.ConnectionLoss);
      await settle();
      expect(events).toEqual(['close:ConnectionLoss']);

      // The commit of the Ack submits the earlier frame first, and the disconnect drops the Ack.
      const kinds = takeKinds(driver);

      if (mode === 'ack') expect(kinds).toEqual(['Cancel']);
      else expect(kinds[0]).toBe('Ack');
    }
  );

  it('should_start_sending_preconnection_messages_before_the_ack_hook', async () => {
    const { driver, calculator } = await createProvider();
    const message = createProgress('x'.repeat(FullBatch.BYTES));
    const events: string[] = [];
    const submit = driver.submit.bind(driver);
    const onAck = vi.fn(() => events.push('ack'));

    try {
      calculator.subscribeAck(onAck);
      calculator.send(message);
      vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
        events.push('submit');

        return submit(batch, sequence);
      });
      deliverOpen(driver, 7);
      await settle();
      expect(events).toEqual(['submit', 'ack']);
      expect(onAck).toHaveBeenCalledWith(calculator.state);
      expect(calculator.state.kind).toBe(ConnectionStateKind.Active);
      expect(calculator.state).toMatchObject({
        kind: ConnectionStateKind.Active,
        id: CONNECTION,
        version: Calculation.version,
        ack: undefined
      });
      expect(takeFrames(driver)).toMatchObject([
        { kind: FrameKind.Ack, id: 7, connection: CONNECTION },
        { kind: FrameKind.Fragment, ends: false },
        { kind: FrameKind.Fragment, ends: true }
      ]);
    } finally {
      driver.disconnect();
    }
  });

  it.each(['pressure', 'disconnect'])('should_encode_an_ack_once_during_%s', async (mode) => {
    const driver = new MemoryDriver();
    let encodedCount = 0;

    class InterruptingCodec extends BinaryPayloadCodec {
      override encodeHandshake(
        handshake: IHandshake,
        kind: HandshakeValue,
        value: unknown,
        writer: BinaryWriter
      ): void {
        super.encodeHandshake(handshake, kind, value, writer);
        if (kind !== HandshakeValue.Ack) return;
        encodedCount++;
        if (mode === 'pressure') driver.queuedBytes = MAX_BUFFERED_BYTES;
        else driver.disconnect();
      }
    }

    const connect = vi.fn(() => new Session({ greeting: 'hello' }));
    const service = new ServiceChannel(startTransport(driver), {
      ...NO_CHECKS,
      codec: new InterruptingCodec(),
      openHandlers: [{ routeOpen: connect }],
      routers: [new Directory()]
    });
    const { channelId, version, versions, handshake } = member.Login;
    const credentials = new member.Credentials({ user: 'ada', token: 't0k' });
    const payload = decodeHex(
      writeToHex((writer) =>
        BinaryPayloadCodec.INSTANCE.encodeHandshake(handshake, HandshakeValue.Open, credentials, writer)
      )
    );
    const openFrame = { ...open(7), protocol: version, fingerprint: versions[version.minor]!.fingerprint, payload };

    await settle();
    driver.take();
    driver.dispatch(
      encode({ channel: channelId, from: Role.Client, connection: NO_CONNECTION, frames: [openFrame as never] })
    );
    await waitForSettlement();
    expect(service.connection).toBeUndefined();
    expect(takeKinds(driver)).toEqual([]);

    driver.queuedBytes = 0;
    driver.resumeWrites();
    await waitForSettlement();
    expect(takeKinds(driver)).toEqual(mode === 'pressure' ? ['Ack'] : []);
    expect(encodedCount).toBe(1);
    expect(connect).toHaveBeenCalledOnce();
    expect(service.closeReason).toBe(mode === 'pressure' ? undefined : ErrorCode.ConnectionLoss);
    driver.disconnect();
  });
});
