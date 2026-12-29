import { DeliveryStatus } from '@typeport/duplex-strategy';
import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import * as tracking from '@typeport/duplex-test-support/fixtures/tracking.client';
import { TrackerChannel, Status } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import {
  createObserver,
  createTracker,
  deliverTracking,
  Tracker
} from '@typeport/duplex-test-support/harness/tracking';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ConnectionStateKind } from '../../src/connection/state.js';
import { PortDriver } from '@typeport/duplex-transport-worker';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { providerWorkerAttachment } from '@typeport/duplex-provider-driver-worker';
import { FrameKind } from '@typeport/duplex-core/wire';
import { Bundle, ChannelError, RuntimeScheduler, Submission } from '@typeport/duplex-transport';
import { EndpointRegistration, NO_CONNECTION } from '@typeport/duplex-transport/endpoint';
import { RelayRegistration } from '@typeport/duplex-transport/relay';
import { ErrorCode, Role } from '@typeport/duplex-core';
import type { NextHandler, RouteContext } from '../../src/index.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { Session } from '@typeport/duplex-test-support/fixtures/login.provider';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import * as service from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  ack,
  addFrame,
  Adder,
  CHANNEL,
  CONNECTION,
  createConnectedClient,
  createConnectedProvider,
  createBatch,
  logFrame,
  Logger,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  open,
  UntrackedPortDriver,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import {
  encode,
  encodeFrame,
  encodeHex,
  encodeSlices,
  TestAliasTable
} from '@typeport/duplex-test-support/harness/frames';
import { Directory, Doorman } from '../support/login.js';
import { connectClient, flushOutput } from '../support/transport/output.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a transport', () => {
  it('should complete competing bundles during continuous writes', async () => {
    const { driver, transport, user } = await connectClient({ metrics: collectTransportMetrics });
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider, Bundle.createWithKey(2));
    const log = new client.Log({ text: 'x'.repeat(64000) });
    const metrics = getTransportMetrics(transport)!;

    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      submit(batch, sequence);

      return Submission.PENDING;
    });
    try {
      user.send(log);
      user.send(log);

      const orderedBytes = metrics.read().orderedBytes!;

      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, logFrame('other'))));
      await vi.waitFor(() => expect(metrics.read().orderedBytes).toBeGreaterThan(orderedBytes));
      for (let i = 0; i < 4; i++) {
        user.send(log);
        driver.completeWrite();
      }

      expect(driver.take().filter((batch) => batch.from === Role.Provider)).toHaveLength(1);
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it('should resume reverse reads during graceful shutdown', async () => {
    const driver = new MemoryDriver();
    const resume = vi.spyOn(driver, 'resume');
    const transport = startTransport(driver);
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const submit = vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
      driver.lastSequence = sequence;

      return Submission.PENDING;
    });

    try {
      relay.port.onmessage = () => relay.port.postMessage('duplex:received');
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, logFrame('forward'))));
      await vi.waitFor(() => expect(submit).toHaveBeenCalledOnce());
      driver.deliver(Role.Provider, CONNECTION, logFrame('reverse'));
      relay.close(ErrorCode.Denial);
      await vi.waitFor(() => expect(resume).toHaveBeenCalledOnce());
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it('should use one capacity decision for a relay close', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider);

    try {
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, logFrame('forward'))));
      await vi.waitFor(() => expect(driver.postedBatches).toHaveLength(1));
      driver.take();
      vi.spyOn(driver, 'getQueuedBytes')
        .mockReturnValueOnce(0)
        .mockReturnValueOnce(16 << 20);
      relay.close(ErrorCode.Denial);
      driver.resumeWrites();
      await transport.drain();
      expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
        { kind: FrameKind.Close, reason: ErrorCode.Denial }
      ]);
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it('should acknowledge a synchronous record before a pending sibling', async () => {
    const driver = new MemoryDriver();
    const ready = vi.spyOn(driver, 'isWritable', 'get').mockReturnValue(false);
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;
    const receipts: number[] = [];
    const peers = [Role.Client, Role.Provider].map((role) => {
      const relay = Relay.attach(transport, client.Calculation.channelId, role, Bundle.createWithKey(role + 1));

      relay.port.onmessage = () => receipts.push(role);

      return relay;
    });

    vi.spyOn(driver, 'submit')
      .mockImplementationOnce((_batch, sequence) => {
        driver.lastSequence = sequence;

        return Submission.COMPLETE;
      })
      .mockImplementation((_batch, sequence) => {
        driver.lastSequence = sequence;

        return Submission.PENDING;
      });
    try {
      for (const [index, relay] of peers.entries()) {
        const orderedBytes = metrics.read().orderedBytes!;

        relay.port.postMessage(encode(createBatch(index, CONNECTION, logFrame('message'))));
        await vi.waitFor(() => expect(metrics.read().orderedBytes).toBeGreaterThan(orderedBytes));
      }

      ready.mockReturnValue(true);
      driver.resumeWrites();
      await vi.waitFor(() => expect(receipts).toEqual([Role.Client]));
      ready.mockReturnValue(false);

      const drain = transport.drain();

      driver.completeWrite();
      await drain;
      await vi.waitFor(() => expect(receipts).toEqual([Role.Client, Role.Provider]));
    } finally {
      driver.disconnect();
      for (const peer of peers) peer.port.close();
    }
  });

  it('should protect relay reservations from snapshot growth', async () => {
    const { driver, transport, observer } = await createObserver();
    const limits = { keys: 4, bytes: 4096, updateBytes: 2048 };

    transport.registerStrategy(new SnapshotStrategy(limits));
    observer.bindDelivery(tracking.Position, SnapshotStrategy, { limits, maxAge: 5000 });
    observer.submitDelivery(new tracking.Position({ entityId: 0, text: 'a' }));

    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    try {
      driver.queuedBytes = (16 << 20) - 1024;
      relay.port.postMessage(encode(createBatch(Role.Provider, CONNECTION, logFrame('x'.repeat(2000)))));
      await vi.waitFor(() => expect(forward).toHaveBeenCalledOnce());
      expect(observer.submitDelivery(new tracking.Position({ entityId: 0, text: 'b' }))).toBe(DeliveryStatus.Replaced);
      expect(() => observer.submitDelivery(new tracking.Position({ entityId: 1, text: 'c' }))).toThrow();
      driver.queuedBytes = 0;
      driver.resumeWrites();
      await transport.drain();
      expect(driver.take().map((batch) => batch.from)).toEqual([Role.Provider]);
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it('should reserve capacity for large relay batches', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const large = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const small = Relay.attach(transport, client.Calculation.channelId, Role.Client);
    const bytes = encode(createBatch(Role.Provider, CONNECTION, logFrame('x'.repeat(2000))));
    const other = encode(createBatch(Role.Client, CONNECTION, logFrame('small')));
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    try {
      driver.queuedBytes = (16 << 20) - other.length;
      large.port.postMessage(bytes);
      await vi.waitFor(() => expect(forward).toHaveBeenCalledOnce());
      small.port.postMessage(other);
      await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(2));
      flushOutput(transport);
      expect(driver.take()).toEqual([]);
      driver.queuedBytes = (16 << 20) - bytes.length;
      driver.resumeWrites();
      flushOutput(transport);
      expect(driver.take().map((batch) => batch.from)).toEqual([Role.Provider]);
      driver.queuedBytes = 0;
      driver.resumeWrites();
      await transport.drain();
      expect(driver.take().map((batch) => batch.from)).toEqual([Role.Client]);
    } finally {
      driver.disconnect();
      small.port.close();
      large.port.close();
    }
  });

  it('should cancel one drain independently', async () => {
    const { driver, transport, user } = await createConnectedClient();
    const cancellation = new AbortController();

    vi.spyOn(driver, 'submit').mockImplementation((_batch, sequence) => {
      driver.lastSequence = sequence;

      return Submission.PENDING;
    });
    user.send(new client.Log({ text: 'message' }));

    const first = transport.drain(cancellation.signal);
    const second = transport.drain();

    cancellation.abort();
    await expect(first).rejects.toBe(cancellation.signal.reason);
    driver.completeWrite();
    await second;
    driver.disconnect();
  });

  it.each([0, 256])('should prioritize waiting relays over direct sends after %i cancellations', async (count) => {
    const scheduler = new RuntimeScheduler();
    const { driver, transport, user } = await connectClient({ scheduler });
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const batch = encode(createBatch(Role.Provider, CONNECTION, logFrame('payload')));
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');
    const controllers = Array.from({ length: count }, () => new AbortController());
    const requests = controllers.map(({ signal }) =>
      user.send(new client.Add({ a: 1n, b: 2n }), { signal }).catch((error: ChannelError) => error.code)
    );

    flushOutput(transport);
    driver.take();

    let retry: (() => void) | undefined;

    vi.spyOn(scheduler, 'scheduleTimeout').mockImplementation((_delay, callback) => {
      retry = callback;

      return () => {
        retry = undefined;
      };
    });
    try {
      driver.queuedBytes = 16 << 20;
      relay.port.postMessage(batch);
      await vi.waitFor(() => expect(forward).toHaveBeenCalledOnce());
      for (const controller of controllers) controller.abort();
      expect(await Promise.all(requests)).toEqual(controllers.map(() => ErrorCode.Cancellation));
      driver.queuedBytes -= batch.length;
      expect(() => user.send(new client.Log({ text: 'direct' }))).toThrow(ChannelError.reject(ErrorCode.Overload));
      flushOutput(transport);
      expect(driver.take()).toEqual([]);
      retry!();
      flushOutput(transport);
      driver.queuedBytes = 0;
      driver.resumeWrites();
      flushOutput(transport);
      expect(driver.take().filter((entry) => entry.from === Role.Provider)).toHaveLength(1);
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it.each([Role.Client, Role.Provider])('should retry a blocked handshake for role %i', async (role) => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);

    driver.queuedBytes = 16 << 20;
    if (role === Role.Client) new client.UserChannel(transport, NO_CHECKS);
    else new provider.CalculatorChannel(transport, NO_CHECKS);
    await settle();
    if (role === Role.Client) driver.deliver(Role.Client, NO_CONNECTION, { kind: FrameKind.Listen });

    const done = vi.fn();
    const drain = transport.drain().then(done);

    await settle();
    expect(done).not.toHaveBeenCalled();
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await drain;
    expect(driver.take().flatMap((entry) => entry.frames.map((frame) => frame.kind))).toEqual([
      role === Role.Client ? FrameKind.Open : FrameKind.Listen
    ]);
    driver.disconnect();
  });

  it('should admit a waiting response builder alongside a relay', async () => {
    const { driver, transport, calculator } = await createConnectedProvider();
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Client);
    const batch = encode(createBatch(Role.Client, CONNECTION, logFrame('payload')));
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');
    const build = vi.fn(() => 3n);

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    class DeferredAdder extends provider.CalculatorRouter {
      override handleAdd(_message: provider.Add, _next: NextHandler<bigint>, context: RouteContext) {
        driver.queuedBytes = 16 << 20;

        return context.respondWith(build);
      }
    }
    calculator.use(new DeferredAdder());
    try {
      driver.deliver(Role.Provider, CONNECTION, addFrame(0, 1n, 2n));
      relay.port.postMessage(batch);
      await vi.waitFor(() => expect(forward).toHaveBeenCalledOnce());
      expect(build).not.toHaveBeenCalled();
      driver.queuedBytes -= batch.length;
      driver.resumeWrites();
      expect(build).toHaveBeenCalledOnce();
      driver.queuedBytes = 0;
      driver.resumeWrites();
      await settle();
      await transport.drain();
      expect(
        driver
          .take()
          .map((entry) => entry.from)
          .sort()
      ).toEqual([Role.Client, Role.Provider].sort());
    } finally {
      driver.disconnect();
      relay.port.close();
    }
  });

  it.each([false, true])('should rotate relay admission with reservation %s', async (reserve) => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const peers = [Role.Client, Role.Provider].map((role) => {
      const relay = Relay.attach(transport, client.Calculation.channelId, role);
      const source = new PortDriver(relay.port, [
        role === Role.Client ? clientWorkerAttachment : providerWorkerAttachment
      ]);
      const detach = source.open({ receive() {}, handleDisconnect() {} });
      const from = role;
      const batch = encode(createBatch(from, CONNECTION, logFrame('payload')));

      return { relay, source, detach, batch };
    });
    const limit = 16 << 20;
    const counts = [0, 0];
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    try {
      driver.queuedBytes = limit;
      for (let turn = 0; turn < 32; turn++) {
        const ready = peers.filter(({ source }) => source.isWritable);

        forward.mockClear();
        for (const { source, batch } of ready) source.submit(batch.slice(), turn + 1);
        await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(ready.length), { interval: 1 });
        if (reserve) {
          driver.queuedBytes = limit - 1;
          driver.resumeWrites();
        }

        driver.queuedBytes = limit - peers[0]!.batch.byteLength;
        driver.resumeWrites();
        flushOutput(transport);
        driver.queuedBytes = limit;

        const batches = driver.take();

        expect(batches).toHaveLength(1);

        const index = batches[0]!.from === Role.Client ? 0 : 1;

        counts[index] = counts[index]! + 1;
        await vi.waitFor(() => expect(peers.some(({ source }) => source.isWritable)).toBe(true), { interval: 1 });
      }

      expect(counts).toEqual([16, 16]);
    } finally {
      driver.disconnect();
      for (const { relay, detach } of peers) {
        detach();
        relay.port.close();
      }
    }
  });

  it('should acknowledge only completed records', async () => {
    const driver = new MemoryDriver();

    const submit = driver.submit.bind(driver);

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      submit(batch, sequence);

      return Submission.PENDING;
    });

    const transport = startTransport(driver);
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Client);
    const source = new PortDriver(relay.port, [clientWorkerAttachment]);
    const detach = source.open({ receive() {}, handleDisconnect() {} });

    try {
      source.submit(encode(createBatch(Role.Client, CONNECTION, logFrame('first'))), 1);
      await vi.waitFor(() => expect(driver.postedBatches).toHaveLength(1));
      for (let i = 0; i < 100; i++) {
        driver.resumeWrites();
        expect(source.isWritable).toBe(false);
      }

      const done = transport.drain();

      driver.completeWrite();
      await done;
      await vi.waitFor(() => expect(source.isWritable).toBe(true));
      source.submit(encode(createBatch(Role.Client, CONNECTION, logFrame('second'))), 2);
      await vi.waitFor(() => expect(driver.postedBatches).toHaveLength(2));
      expect(source.isWritable).toBe(false);

      const failed = transport.drain();

      driver.disconnect();
      await expect(failed).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ConnectionLoss));
    } finally {
      detach();
      relay.close(ErrorCode.ClosedChannel);
    }
  });

  it('should dispatch notifications before a matching close', () => {
    const driver = new MemoryDriver();
    const logger = new Logger();
    const calculator = new provider.CalculatorChannel(startTransport(driver), { ...NO_CHECKS, routers: [logger] });

    driver.deliver(Role.Provider, NO_CONNECTION, open());
    driver.deliver(Role.Provider, CONNECTION, logFrame('first'), { kind: FrameKind.Close, reason: ErrorCode.Denial });
    expect(logger.loggedTexts).toEqual(['first']);
    calculator.close();
  });

  it.each([0, 2])(
    'should recover from bidirectional saturation with %i relays',
    async (hops) => {
      const { port1, port2 } = new MessageChannel();
      const ports = [port1, port2];
      const roles = [clientWorkerAttachment, providerWorkerAttachment];
      let remote = port2;

      for (let hop = 0; hop < hops; hop++) {
        const next = new MessageChannel();
        const left = startTransport(new PortDriver(remote, roles));
        const right = startTransport(new PortDriver(next.port1, roles));

        for (const [source, target] of [
          [left, right],
          [right, left]
        ] as const) {
          const from = Relay.attach(source, client.Calculation.channelId, Role.Provider).port;
          const to = Relay.attach(target, client.Calculation.channelId, Role.Client).port;

          from.onmessage = ({ data }) => to.postMessage(data);
          to.onmessage = ({ data }) => from.postMessage(data);
          ports.push(from, to);
        }

        ports.push(next.port1, next.port2);
        remote = next.port2;
      }

      const drivers = [new PortDriver(port1, roles), new PortDriver(remote, roles)];
      const transports = drivers.map((driver) => startTransport(driver));
      const users = transports.map((transport) => new client.UserChannel(transport, NO_CHECKS));
      const add = new client.Add({ a: 1n, b: 2n });

      try {
        for (const transport of transports) new provider.CalculatorChannel(transport, NO_CHECKS).use(new Adder());
        for (const user of users) expect(await user.send(add)).toBe(3n);
        await vi.waitFor(() => expect(drivers.every((driver) => driver.isWritable)).toBe(true));

        const calls = users.map((user) => {
          const responses = Array.from({ length: 5000 }, () => user.send(add));
          const log = new client.Log({ text: 'x'.repeat(3_900_000) });

          for (let i = 0; i < 5; i++) user.send(log);

          return Promise.allSettled(responses);
        });

        for (const responses of await Promise.all(calls)) {
          const completed = responses.filter((response) => response.status === 'fulfilled');
          const rejected = responses.filter((response) => response.status === 'rejected');

          expect(completed.length).toBeGreaterThan(0);
          for (const response of completed) expect(response.value).toBe(3n);
          for (const response of rejected) expect(response.reason).toEqual(ChannelError.reject(ErrorCode.Overload));
        }

        for (const user of users) expect(await user.send(add)).toBe(3n);
      } finally {
        for (const port of ports) port.close();
      }
    },
    10000
  );

  it.each([0, 8192])('should acknowledge a relay batch with %i bytes already queued', async (queuedBytes) => {
    const driver = new MemoryDriver();
    const scheduler = new RuntimeScheduler();
    const transport = startTransport(driver, { scheduler });
    const retry = vi.spyOn(scheduler, 'scheduleTimeout');
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Client);
    const source = new PortDriver(relay.port, [clientWorkerAttachment]);
    const detach = source.open({ receive() {}, handleDisconnect() {} });

    try {
      driver.queuedBytes = queuedBytes;
      source.submit(encode(createBatch(Role.Client, CONNECTION, logFrame('first'))), 1);
      await vi.waitFor(() => expect(source.isWritable).toBe(true));
      expect(driver.postedBatches).toHaveLength(1);
      expect(retry).not.toHaveBeenCalled();
    } finally {
      detach();
      relay.close(ErrorCode.ClosedChannel);
    }
  });

  it('should copy fragments before releasing their buffers', () => {
    const link = new MemoryLink();

    vi.spyOn(link.scheduler, 'getTime').mockReturnValue(0);

    const logger = new Logger();
    const calculator = new provider.CalculatorChannel(link.providerTransport, {
      ...NO_CHECKS,
      routers: [logger]
    });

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

  it.each([true, false])('should retain mixed batches with retaining slice first %s', (retainedFirst) => {
    const link = new MemoryLink();
    const transport = link.providerTransport;
    const retained: Uint8Array[] = [];

    new provider.CalculatorChannel(transport, NO_CHECKS);

    new EndpointRegistration(transport, { channel: 'retaining', channelId: CHANNEL + 1 }, Role.Provider).attach({
      receive: ({ batch }) => retained.push(batch),
      handleDisconnect() {},
      close() {}
    });

    const channels = retainedFirst ? [CHANNEL + 1, CHANNEL] : [CHANNEL, CHANNEL + 1];
    const bytes = encodeFrame(logFrame('a fragment'));
    const payload = encodeSlices(
      channels.map((channel) => ({
        route: { from: Role.Client, channel, connection: CONNECTION },
        bytes,
        finalFragment: true
      }))
    );

    expect(link.provider.receiver!.receiveReusable!(payload)).toBe(false);
    expect(retained).toEqual([payload]);
  });

  it('should defer small writes after the first fragment flush', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);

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

  it('should batch channel opens in the same turn', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const user = new client.UserChannel(transport, NO_CHECKS);

    new member.MemberChannel(transport, { ...NO_CHECKS, open: new member.Credentials({ user: 'ada', token: 't0k' }) });
    await waitForSettlement();

    const postedBatches = driver.postedBatches.splice(0);

    expect(postedBatches).toHaveLength(1);

    const slices = new TestAliasTable().read(postedBatches[0]);

    expect(slices.map((slice) => slice.channel)).toEqual([client.Calculation.channelId, member.Login.channelId]);
    expect(user.connection).toBeUndefined();
  });

  it('should write one batch per bundle', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);

    new client.UserChannel(transport, { ...NO_CHECKS, bundle: Bundle.createWithKey(7) });
    new member.MemberChannel(transport, { ...NO_CHECKS, open: new member.Credentials({ user: 'ada', token: 't0k' }) });
    await waitForSettlement();

    const postedBatches = driver.postedBatches.splice(0);
    const aliases = new TestAliasTable();

    expect(postedBatches.map((batch) => aliases.read(batch).map((slice) => slice.channel))).toEqual([
      [client.Calculation.channelId],
      [member.Login.channelId]
    ]);
  });

  it('should preserve channel order across bundles', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);

    await waitForSettlement();
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'first' }));
    user.send(new client.Log({ text: 'second' }), { bundle: Bundle.createWithKey(1) });
    user.send(new client.Log({ text: 'third' }));
    await waitForSettlement();

    const aliases = new TestAliasTable();
    const frames = driver.postedBatches
      .splice(0)
      .map((batch) => aliases.read(batch).reduce((count, slice) => count + slice.frames.length, 0));

    expect(frames).toEqual([1, 1, 1]);
  });

  it('should announce an alias once before reuse', async () => {
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver), NO_CHECKS);

    await settle();
    driver.postedBatches.splice(0);
    driver.deliver(Role.Client, NO_CONNECTION, ack());
    user.send(new client.Log({ text: 'first' }));
    await settle();
    user.send(new client.Log({ text: 'second' }));
    await settle();

    const aliases = new TestAliasTable();
    const keys = driver.postedBatches.flatMap((batch) => aliases.readKeyedSlices(batch).map(({ key }) => key));

    expect(keys).toEqual(['Announcement', 'Alias']);
  });

  it('should multiplex protocols', async () => {
    const ports = new MessageChannel();
    const clientTransport = startTransport(new UntrackedPortDriver(ports.port1));
    const providerTransport = startTransport(new UntrackedPortDriver(ports.port2));
    const user = new client.UserChannel(clientTransport, NO_CHECKS);
    const memberChannel = new member.MemberChannel(clientTransport, {
      ...NO_CHECKS,
      open: new member.Credentials({ user: 'ada', token: 't0k' })
    });
    const calculator = new provider.CalculatorChannel(providerTransport, NO_CHECKS).use(new Adder());
    const doorman = new service.ServiceChannel(providerTransport, {
      ...NO_CHECKS,
      handshakeHandlers: [new Doorman()],
      routers: [new Directory()]
    });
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

  it('should reject duplicate peer channels', () => {
    const transport = startTransport(new MemoryDriver());

    new client.UserChannel(transport, NO_CHECKS);

    const createSecondChannel = () => new client.UserChannel(transport, NO_CHECKS);

    expect(createSecondChannel).toThrow(TypeError);
  });

  it('should defer port acknowledgements under backpressure', async () => {
    const driver = new MemoryDriver();
    const relay = Relay.attach(startTransport(driver), client.Calculation.channelId, Role.Client);
    const source = new PortDriver(relay.port, [clientWorkerAttachment]);
    const user = new client.UserChannel(startTransport(source), NO_CHECKS);

    driver.queuedBytes = 16 * 1024 * 1024;
    await waitForSettlement();
    expect(source.isWritable).toBe(false);

    const pendingBytes = source.getQueuedBytes();

    for (let i = 0; i < 100; i++) user.send(new client.Log({ text: String(i) }));
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(source.getQueuedBytes()).toBe(pendingBytes);
    expect(driver.postedBatches).toHaveLength(0);
    driver.queuedBytes = 0;
    await vi.waitFor(() => expect(source.isWritable).toBe(true));
    expect(driver.postedBatches).toHaveLength(1);
    user.close();
    relay.close(ErrorCode.ClosedChannel);
  });

  it('should reset snapshot bindings on connection ID reuse', async () => {
    const { driver, transport, tracker } = await createTracker();
    const limits = { keys: 3, bytes: 1024, updateBytes: 512 };

    transport.registerStrategy(new SnapshotStrategy(limits));
    tracker.bindDelivery(Status, SnapshotStrategy, { limits, maxAge: 5000 });
    tracker.submitDelivery(new Status({ entityId: 1, text: 'old' }));
    deliverTracking(driver, Role.Client, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    deliverTracking(driver, Role.Client, NO_CONNECTION, open());
    await settle();
    expect(tracker.connection).toBe(CONNECTION);
    expect(transport.getDeliveryStats(SnapshotStrategy)?.invalidated).toBe(1);
    expect(() => tracker.submitDelivery(new Status({ entityId: 1, text: 'unbound' }))).toThrow();
    tracker.bindDelivery(Status, SnapshotStrategy, { limits, maxAge: 5000 });
    expect(tracker.submitDelivery(new Status({ entityId: 1, text: 'new' }))).toBe(DeliveryStatus.Stored);
    tracker.close();
  });

  it.each([false, true])('should interleave events and snapshot fragments with relay %s', async (relayed) => {
    const ports = new MessageChannel();
    const destination = new PortDriver(ports.port1, [clientWorkerAttachment]);
    const relay = relayed
      ? Relay.attach(startTransport(destination), tracking.Tracking.channelId, Role.Client)
      : undefined;
    const source = relay ? new PortDriver(relay.port, [clientWorkerAttachment]) : destination;
    const transport = startTransport(source);
    const observer = new tracking.ObserverChannel(transport, NO_CHECKS);
    const logger = new Tracker();
    const tracker = new TrackerChannel(
      startTransport(new PortDriver(ports.port2, [providerWorkerAttachment])),
      NO_CHECKS
    ).use(logger);
    const limits = { keys: 4, bytes: 512000, updateBytes: 256000 };
    const options = { limits, maxAge: 10000, interval: 10 };

    transport.registerStrategy(new SnapshotStrategy(limits));
    try {
      expect(() => observer.bindDelivery(tracking.Position, SnapshotStrategy, options)).toThrow();
      await observer.send(new tracking.Echo({ value: 3 }));
      await transport.drain();
      observer.bindDelivery(tracking.Position, SnapshotStrategy, options);

      const world = 'w'.repeat(1_048_576);
      const position = 'p'.repeat(200_000);
      const stall = vi.spyOn(source, 'isWritable', 'get').mockReturnValue(false);

      observer.send(new tracking.Event({ text: world }));
      observer.submitDelivery(new tracking.Position({ entityId: 1, text: 'old' }));
      observer.submitDelivery(new tracking.Position({ entityId: 2, text: 'second' }));
      await new Promise((resolve) => setTimeout(resolve, 25));
      expect(observer.submitDelivery(new tracking.Position({ entityId: 1, text: position }))).toBe(
        DeliveryStatus.Replaced
      );
      observer.sendPrompt(new tracking.Event({ text: 'input' }));
      expect(transport.getDeliveryStats(SnapshotStrategy)?.committed).toBe(0);
      stall.mockRestore();

      const write = source.submit.bind(source);

      vi.spyOn(source, 'submit').mockImplementation((batch, sequence) => {
        const status = write(batch, sequence);

        if (
          transport.getDeliveryStats(SnapshotStrategy)?.committed === 1 &&
          transport.getDeliveryStats(SnapshotStrategy)?.pendingKeys === 1
        ) {
          expect(observer.submitDelivery(new tracking.Position({ entityId: 1, text: 'latest' }))).toBe(
            DeliveryStatus.Stored
          );
          observer.send(new tracking.Event({ text: 'event' }));
          observer.flushDelivery();
        }

        return status;
      });
      flushOutput(transport);
      await vi.waitFor(() => expect(logger.updates).toHaveLength(6));
      expect(logger.updates).toEqual([world, 'input', position, 'second', 'event', 'latest']);
      expect(transport.getDeliveryStats(SnapshotStrategy)).toMatchObject({
        pendingBytes: 0,
        committed: 3,
        replaced: 1
      });
      await expect(observer.send(new tracking.Echo({ value: 5 }))).resolves.toBe(5);
    } finally {
      observer.close();
      tracker.close();
      relay?.close(ErrorCode.ClosedChannel);
      ports.port1.close();
      ports.port2.close();
    }
  });

  it.each([0, 1, 2])('should preserve fragmented notifications across %i relays', async (hops) => {
    const ports = new MessageChannel();
    const destination = new PortDriver(ports.port1, [clientWorkerAttachment]);
    const relay =
      hops > 0 ? Relay.attach(startTransport(destination), client.Calculation.channelId, Role.Client) : undefined;
    const second =
      hops === 2
        ? Relay.attach(
            startTransport(new PortDriver(relay!.port, [clientWorkerAttachment])),
            client.Calculation.channelId,
            Role.Client
          )
        : undefined;
    const source =
      relay === undefined ? destination : new PortDriver(second?.port ?? relay.port, [clientWorkerAttachment]);
    const user = new client.UserChannel(startTransport(source), NO_CHECKS);
    const logger = new Logger();
    const calculator = new provider.CalculatorChannel(
      startTransport(new PortDriver(ports.port2, [providerWorkerAttachment])),
      NO_CHECKS
    )
      .use(logger)
      .use(new Adder());

    try {
      await user.send(new client.Add({ a: 1n, b: 2n }));
      await vi.waitFor(() => expect(source.isWritable).toBe(true));

      const stall = hops > 0 ? vi.spyOn(destination, 'getQueuedBytes').mockReturnValue(16 << 20) : undefined;
      const texts = [100, 65_530, 65_536, 96_000, 131_072, 200_000, 1_048_576].map(
        (size, index) => `${index}${'0123456789abcdef'.repeat(Math.ceil(size / 16)).slice(1, size)}`
      );

      for (const [index, text] of texts.entries())
        user.send(new client.Log({ text }), { bundle: Bundle.createWithKey((index % 2) + 1) });
      if (stall !== undefined) {
        await vi.waitFor(() => expect(source.isWritable).toBe(false));
        expect(logger.loggedTexts).toEqual([]);
        stall.mockRestore();
      }

      await expect(user.send(new client.Add({ a: 3n, b: 4n }))).resolves.toBe(7n);
      expect(logger.loggedTexts).toEqual(texts);
    } finally {
      user.close();
      calculator.close();
      second?.close(ErrorCode.ClosedChannel);
      relay?.close(ErrorCode.ClosedChannel);
      ports.port1.close();
      ports.port2.close();
    }
  });

  it('should route requests through a relay port', async () => {
    const ports = new MessageChannel();
    const clientTransport = startTransport(new PortDriver(ports.port1, [clientWorkerAttachment]));
    const relayTransport = startTransport(new PortDriver(ports.port2, [providerWorkerAttachment]));
    const user = new client.UserChannel(clientTransport, NO_CHECKS);
    const { port } = Relay.attach(relayTransport, provider.Calculation.channelId, Role.Provider);
    const calculator = new provider.CalculatorChannel(
      startTransport(new PortDriver(port, [providerWorkerAttachment])),
      NO_CHECKS
    ).use(new Adder());
    const sum = await user.send(new client.Add({ a: 2n, b: 3n }));

    expect(sum).toBe(5n);
    user.close();
    calculator.close();
    await waitForSettlement();
    port.close();
    ports.port1.close();
    ports.port2.close();
  });

  it.each([false, true])('should propagate relay close reasons to both peers when stalled %s', async (stalled) => {
    const ports = new MessageChannel();
    const clientTransport = startTransport(new PortDriver(ports.port1, [clientWorkerAttachment]));
    const relayDriver = new PortDriver(ports.port2, [providerWorkerAttachment]);
    const relayTransport = startTransport(relayDriver);
    const user = new client.UserChannel(clientTransport, NO_CHECKS);
    const relay = Relay.attach(relayTransport, provider.Calculation.channelId, Role.Provider);
    const calculator = new provider.CalculatorChannel(
      startTransport(new PortDriver(relay.port, [providerWorkerAttachment])),
      NO_CHECKS
    ).use(new Adder());
    const closeReasons: ErrorCode[] = [];

    calculator.subscribeClose(({ reason }) => closeReasons.push(reason));
    await user.send(new client.Add({ a: 2n, b: 3n }));

    const stall = stalled ? vi.spyOn(relayDriver, 'getQueuedBytes').mockReturnValue(16 << 20) : undefined;

    relay.close(ErrorCode.Panic);
    await waitForSettlement();

    expect(closeReasons).toEqual([ErrorCode.Panic]);
    stall?.mockRestore();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.Panic);
    expect(closeReasons).toEqual([ErrorCode.Panic]);
    calculator.close();
    relay.port.close();
    ports.port1.close();
    ports.port2.close();
  });

  it('should close the relayed channel on disconnect', async () => {
    const ports = new MessageChannel();
    const providerTransport = startTransport(new PortDriver(ports.port1, [providerWorkerAttachment]));
    const relayDriver = new PortDriver(ports.port2, [clientWorkerAttachment]);
    const relayTransport = startTransport(relayDriver);
    const relay = Relay.attach(relayTransport, client.Calculation.channelId, Role.Client);
    const relayedChannel = new client.UserChannel(
      startTransport(new PortDriver(relay.port, [clientWorkerAttachment])),
      NO_CHECKS
    );

    new provider.CalculatorChannel(providerTransport, NO_CHECKS).use(new Adder());
    await relayedChannel.send(new client.Add({ a: 2n, b: 3n }));
    ports.port1.close();

    await expect(relayedChannel.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    relay.port.close();
    ports.port1.close();
    ports.port2.close();
  });
});

describe('credit', () => {
  it('should share batch capacity across channels', async () => {
    const ports = new MessageChannel();
    const clientDriver = new UntrackedPortDriver(ports.port1);
    const sentBatches: Uint8Array[] = [];
    const submit = clientDriver.submit.bind(clientDriver);

    clientDriver.submit = (batch) => {
      sentBatches.push(batch.slice());

      return submit(batch);
    };

    const clientTransport = startTransport(clientDriver);
    const providerTransport = startTransport(new UntrackedPortDriver(ports.port2));
    const user = new client.UserChannel(clientTransport, NO_CHECKS);
    const memberChannel = new member.MemberChannel(clientTransport, {
      ...NO_CHECKS,
      open: new member.Credentials({ user: 'ada', token: 't0k' })
    });

    new provider.CalculatorChannel(providerTransport, NO_CHECKS).use(new Adder());
    new service.ServiceChannel(providerTransport, {
      ...NO_CHECKS,
      handshakeHandlers: [new Doorman()],
      routers: [new Directory()]
    });
    await Promise.all([memberChannel.send(new member.Whoami()), user.send(new client.Add({ a: 0n, b: 0n }))]);

    const initialBatchCount = sentBatches.length;
    const logText = 'x'.repeat(30_000);

    void memberChannel.send(new member.Whoami());
    for (let log = 0; log < 3; log++) user.send(new client.Log({ text: logText }));
    expect(sentBatches.length - initialBatchCount).toBe(1);
    await settle();

    const aliases = new TestAliasTable();
    const frameCounts = sentBatches.map((batch) =>
      aliases.read(batch).map((slice) => [slice.channel, slice.frames.length])
    );

    expect(frameCounts.slice(initialBatchCount)).toEqual([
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

describe('a disconnected transport', () => {
  it('should reject relay registration after disconnect', () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Client);

    driver.disconnect();
    relay.port.close();
    expect(() => Relay.attach(transport, client.Calculation.channelId, Role.Client)).toThrow(
      ChannelError.createChannelEnd(ErrorCode.ConnectionLoss)
    );
  });

  it('should close channels attached after disconnect', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);

    new provider.CalculatorChannel(transport, NO_CHECKS);
    driver.disconnect();

    const user = new client.UserChannel(transport, NO_CHECKS);

    await expect(user.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
  });

  it('should reject a second live transport on the same driver and allow rebind after disconnect', async () => {
    const driver = new MemoryDriver();
    const first = startTransport(driver);
    const channel = new client.UserChannel(first, NO_CHECKS);

    expect(() => startTransport(driver)).toThrow(TypeError);
    // Closing the channel leaves the transport idle: still owned, and idle reuse of the same transport works.
    channel.close();
    await channel.closeEvent;
    expect(() => startTransport(driver)).toThrow(TypeError);

    const reused = new client.UserChannel(first, NO_CHECKS);

    driver.disconnect();
    expect(first.endReason).toBe(ErrorCode.ConnectionLoss);
    await expect(reused.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);

    const second = startTransport(driver);

    expect(second.endReason).toBeUndefined();
    driver.disconnect();
  });

  it('should roll back driver ownership when transport startup throws', () => {
    const driver = new MemoryDriver();

    Object.defineProperty(driver, 'setIdle', {
      configurable: true,
      value: vi.fn(() => {
        throw new Error('idle failed');
      })
    });

    expect(() => startTransport(driver)).toThrow('idle failed');
    expect(driver.isOpen).toBe(false);
    delete (driver as { setIdle?: unknown }).setIdle;

    const recovered = startTransport(driver);

    expect(recovered.endReason).toBeUndefined();
    driver.disconnect();
  });

  it('should notify subscribers when the handshake starts', async () => {
    const user = new client.UserChannel(startTransport(new MemoryDriver()), NO_CHECKS);
    let handshakeStarted = false;

    user.subscribeHandshake(() => (handshakeStarted = true));
    await settle();
    expect(handshakeStarted).toBe(true);
  });
});
