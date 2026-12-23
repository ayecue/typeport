import { BinaryWriter } from '@typeport/typecast-binary';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { ConnectionStateKind } from '../../src/channel/connection/state.js';
import { NO_CONNECTION } from '../../src/const.js';
import { FrameKind } from '../../src/definition.generated.js';
import { BatchWriter } from '../../src/frame/batch.js';
import { SliceKeyKind } from '../../src/frame/route.js';
import { Bundle, CORE, EntropyUnavailable, ErrorCode, Transport, Role, Security } from '../../src/index.js';
import { SecurityRole } from '../../src/security/handshake.js';
import * as client from '../calculator.client.generated.js';
import * as provider from '../calculator.provider.generated.js';
import { Session } from '../login.provider.generated.js';
import * as member from '../login.client.generated.js';
import * as service from '../login.provider.generated.js';
import {
  ack,
  Adder,
  CHANNEL,
  CONNECTION,
  createBatch,
  logFrame,
  Logger,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  open,
  PortDriver,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '../support/channel.js';
import { encode, encodeFrame, encodeHex, TestAliases } from '../support/frames.js';
import { Doorman } from '../support/login.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a transport', () => {
  it('releases fragment storage only after copying the bytes into the assembled message', () => {
    const link = new MemoryLink();
    const logger = new Logger();
    const calculator = new provider.CalculatorChannel(link.provider, NO_CHECKS);

    calculator.use(logger);

    const receiver = link.provider.receiver!;

    receiver.receive(encode(createBatch(Role.Client, NO_CONNECTION, open())));

    const frame = encodeFrame(logFrame('first notification'));
    const first = encode(
      createBatch(Role.Client, CONNECTION, {
        kind: FrameKind.Fragment,
        ends: false,
        bytes: encodeHex(frame.subarray(0, -2))
      })
    );

    expect(receiver.receiveReusable!(first)).toBe(true);
    first.fill(0);

    const complete = encode(createBatch(Role.Client, CONNECTION, logFrame('second notification')));

    expect(receiver.receiveReusable!(complete)).toBe(false);
    expect(logger.loggedTexts).toEqual([]);

    const last = encode(
      createBatch(Role.Client, CONNECTION, {
        kind: FrameKind.Fragment,
        ends: true,
        bytes: encodeHex(frame.subarray(-2))
      })
    );

    expect(receiver.receiveReusable!(last)).toBe(true);
    expect(logger.loggedTexts).toEqual(['first notification', 'second notification']);
  });

  it.each([true, false])('keeps mixed batches when the retaining slice comes first: %s', (retainedFirst) => {
    const link = new MemoryLink();
    const transport = new Transport(link.provider);
    const retained: Uint8Array[] = [];

    new provider.CalculatorChannel(transport, NO_CHECKS);
    transport.attach(CHANNEL + 1, Role.Provider, {
      receive: ({ batch }) => retained.push(batch),
      handleDisconnect() {},
      close() {}
    });

    const batch = new BatchWriter(new BinaryWriter(), CORE.major, 2);
    const channels = retainedFirst ? [CHANNEL + 1, CHANNEL] : [CHANNEL, CHANNEL + 1];
    const bytes = encodeFrame(logFrame('a fragment'));

    for (const channel of channels) {
      const route = { from: Role.Client, channel, connection: CONNECTION };

      batch.writeFragment({ kind: SliceKeyKind.NoAlias, route }, bytes, 0, bytes.length, true);
    }

    const payload = batch.finish();

    expect(link.provider.receiver!.receiveReusable!(payload)).toBe(false);
    expect(retained).toEqual([payload]);
  });

  it('defers pending fragments and small writes to the scheduled flush', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(driver, NO_CHECKS);

    await settle();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'x'.repeat(256 * 1024) }));
    expect(driver.postedBatches).toHaveLength(1);
    for (let index = 0; index < 8; index++) user.send(new client.Log({ text: 'small' }));
    expect(driver.postedBatches).toHaveLength(1);
    user.send(new client.Log({ text: 'x'.repeat(64 * 1024) }));
    expect(driver.postedBatches).toHaveLength(2);
    await waitForSettlement();
    expect(driver.postedBatches.length).toBeGreaterThanOrEqual(6);
  });

  it('should write what its channels send in one task as one batch', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(driver, NO_CHECKS);

    new member.MemberChannel(driver, new member.Credentials({ user: 'ada', token: 't0k' }), NO_CHECKS);
    await waitForSettlement();

    const postedBatches = driver.postedBatches.splice(0);

    expect(postedBatches).toHaveLength(1);

    const slices = new TestAliases().read(postedBatches[0]);

    expect(slices.map((slice) => slice.channel)).toEqual([client.Calculation.channelId, member.Login.channelId]);
    expect(user.connection).toBeUndefined();
  });

  it('should write a batch for each bundle', async () => {
    const driver = new MemoryDriver();

    new client.UserChannel(driver, { ...NO_CHECKS, bundle: Bundle.createWithKey(7) });
    new member.MemberChannel(driver, new member.Credentials({ user: 'ada', token: 't0k' }), NO_CHECKS);
    await waitForSettlement();

    const postedBatches = driver.postedBatches.splice(0);
    const aliases = new TestAliases();

    expect(postedBatches.map((batch) => aliases.read(batch).map((slice) => slice.channel))).toEqual([
      [client.Calculation.channelId],
      [member.Login.channelId]
    ]);
  });

  it('should send a message in the bundle it is sent with, after what its channel sent before', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(driver, NO_CHECKS);

    await waitForSettlement();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'first' }));
    user.send(new client.Log({ text: 'second' }), { bundle: Bundle.createWithKey(1) });
    user.send(new client.Log({ text: 'third' }));
    await waitForSettlement();

    const aliases = new TestAliases();
    const frames = driver.postedBatches
      .splice(0)
      .map((batch) => aliases.read(batch).reduce((count, slice) => count + slice.frames.length, 0));

    expect(frames).toEqual([1, 1, 1]);
  });

  it('should announce an alias once, then use it', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(driver, NO_CHECKS);

    await settle();
    driver.postedBatches.splice(0);
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    user.send(new client.Log({ text: 'first' }));
    await settle();
    user.send(new client.Log({ text: 'second' }));
    await settle();

    const aliases = new TestAliases();
    const keys = driver.postedBatches.flatMap((batch) => aliases.readKeyedSlices(batch).map(({ key }) => key.kind));

    expect(keys).toEqual([SliceKeyKind.Announcement, SliceKeyKind.Alias]);
  });

  it('should carry the channels of two protocols over one transport', async () => {
    const ports = new MessageChannel();
    const near = new Transport(new PortDriver(ports.port1));
    const far = new Transport(new PortDriver(ports.port2));
    const user = new client.UserChannel(near, NO_CHECKS);
    const memberChannel = new member.MemberChannel(
      near,
      new member.Credentials({ user: 'ada', token: 't0k' }),
      NO_CHECKS
    );
    const calculator = new provider.CalculatorChannel(far, NO_CHECKS).use(new Adder());
    const doorman = new service.ServiceChannel(far, NO_CHECKS).use(new Doorman());
    const [sum, name] = await Promise.all([
      user.send(new client.Add({ a: 2n, b: 3n })),
      memberChannel.send(new member.Whoami())
    ]);

    expect(sum).toBe(5n);
    expect(name).toBe('ada');
    expect(
      memberChannel.state.kind === ConnectionStateKind.Active
        ? (memberChannel.state.ack as member.Session).greeting
        : undefined
    ).toBe('hello, ada');
    for (const channel of [user, memberChannel, calculator, doorman]) channel.close();
    ports.port1.close();
    ports.port2.close();
  });

  it('should refuse a second channel of the same peer of a protocol', () => {
    const driver = new MemoryDriver();

    new client.UserChannel(driver, NO_CHECKS);

    const createSecondChannel = () => new client.UserChannel(driver, NO_CHECKS);

    expect(createSecondChannel).toThrow(TypeError);
  });

  it('should serve from a channel spawned behind a port', async () => {
    const ports = new MessageChannel();
    const near = new Transport(new PortDriver(ports.port1));
    const far = new Transport(new PortDriver(ports.port2));
    const user = new client.UserChannel(near, NO_CHECKS);
    const { port } = far.relay(provider.Calculation, provider.CalculationPeer.Calculator);
    const calculator = new provider.CalculatorChannel(new PortDriver(port), NO_CHECKS).use(new Adder());
    const sum = await user.send(new client.Add({ a: 2n, b: 3n }));

    expect(sum).toBe(5n);
    user.close();
    calculator.close();
    await waitForSettlement();
    port.close();
    ports.port1.close();
    ports.port2.close();
  });

  it('should close a relayed connection on both sides with the reason the relay closes with', async () => {
    const ports = new MessageChannel();
    const near = new Transport(new PortDriver(ports.port1));
    const far = new Transport(new PortDriver(ports.port2));
    const user = new client.UserChannel(near, NO_CHECKS);
    const relay = far.relay(provider.Calculation, provider.CalculationPeer.Calculator);
    const calculator = new provider.CalculatorChannel(new PortDriver(relay.port), NO_CHECKS).use(new Adder());
    const ends: ErrorCode[] = [];

    calculator.subscribeClose(({ reason }) => ends.push(reason));
    await user.send(new client.Add({ a: 2n, b: 3n }));
    relay.close(ErrorCode.Panic);
    await waitForSettlement();

    await expect(user.closeEvent).resolves.toBe(ErrorCode.Panic);
    expect(ends).toEqual([ErrorCode.Panic]);
    calculator.close();
    relay.port.close();
    ports.port1.close();
    ports.port2.close();
  });

  it('should close a relayed connection for the relayed channel when the transport disconnects', async () => {
    const ports = new MessageChannel();
    const near = new Transport(new PortDriver(ports.port1));
    const farDriver = new PortDriver(ports.port2);
    const far = new Transport(farDriver);
    const relay = far.relay(client.Calculation, client.CalculationPeer.User);
    const relayedChannel = new client.UserChannel(new PortDriver(relay.port), NO_CHECKS);

    new provider.CalculatorChannel(near, NO_CHECKS).use(new Adder());
    await relayedChannel.send(new client.Add({ a: 2n, b: 3n }));
    farDriver.disconnect();

    await expect(relayedChannel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    relay.port.close();
    ports.port1.close();
    ports.port2.close();
  });
});

describe('credit', () => {
  it('should give each channel its share of a batch', async () => {
    const ports = new MessageChannel();
    const nearDriver = new PortDriver(ports.port1);
    const sentBatches: Uint8Array[] = [];
    const send = nearDriver.send.bind(nearDriver);

    nearDriver.send = (batch) => {
      sentBatches.push(batch.slice());
      send(batch);
    };

    const near = new Transport(nearDriver);
    const far = new Transport(new PortDriver(ports.port2));
    const user = new client.UserChannel(near, NO_CHECKS);
    const memberChannel = new member.MemberChannel(
      near,
      new member.Credentials({ user: 'ada', token: 't0k' }),
      NO_CHECKS
    );

    new provider.CalculatorChannel(far, NO_CHECKS).use(new Adder());
    new service.ServiceChannel(far, NO_CHECKS).use(new Doorman());
    await Promise.all([memberChannel.send(new member.Whoami()), user.send(new client.Add({ a: 0n, b: 0n }))]);

    const before = sentBatches.length;
    const long = 'x'.repeat(30_000);

    void memberChannel.send(new member.Whoami());
    for (let log = 0; log < 3; log++) user.send(new client.Log({ text: long }));
    expect(sentBatches.length - before).toBe(1);
    await settle();

    const aliases = new TestAliases();
    const read = sentBatches.map((batch) => aliases.read(batch).map((slice) => [slice.channel, slice.frames.length]));

    expect(read.slice(before)).toEqual([
      [
        [member.Login.channelId, 1],
        [client.Calculation.channelId, 1]
      ],
      [[client.Calculation.channelId, 2]]
    ]);
    ports.port1.close();
    ports.port2.close();
  });
});

describe('the transport of a permanently closed transport', () => {
  it('should close a channel attached after its transport disconnected', async () => {
    const driver = new MemoryDriver();
    const transport = new Transport(driver);

    new provider.CalculatorChannel(transport, NO_CHECKS);
    driver.disconnect();

    const user = new client.UserChannel(transport, NO_CHECKS);

    await expect(user.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
  });

  it('should close what attaches to a transport it has no secret randomness for', async () => {
    const driver = new MemoryDriver();
    const transport = new Transport(driver, {
      security: new Security({
        role: SecurityRole.Initiator,
        fillRandomBytes: () => {
          throw new EntropyUnavailable();
        }
      })
    });
    const user = new client.UserChannel(transport, NO_CHECKS);

    await expect(user.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(driver.postedBatches).toEqual([]);
  });

  it('should not become the transport of a driver when its security fails to start', () => {
    const driver = new MemoryDriver();
    const security = new Security({
      role: SecurityRole.Initiator,
      fillRandomBytes: () => {
        throw new RangeError('no bytes');
      }
    });
    const createTransport = () => new Transport(driver, { security });

    expect(createTransport).toThrow(RangeError);

    const transport = Transport.resolve(driver);

    expect(transport.endReason).toBeUndefined();
    expect(transport.matchesSecurity(undefined)).toBe(true);
  });

  it('should let hooks registered right after a channel see its first state', async () => {
    const user = new client.UserChannel(new MemoryDriver(), NO_CHECKS);
    let openState = false;

    user.subscribeOpen(() => (openState = true));
    await settle();
    expect(openState).toBe(true);
  });
});
