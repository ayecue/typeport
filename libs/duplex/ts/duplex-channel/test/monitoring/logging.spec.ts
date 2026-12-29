import { FailureCategory } from '@typeport/duplex-transport';
import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import type { LogReader } from '@typeport/duplex-event-log';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { LogLevel, LogEventKind, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { PortDriver } from '@typeport/duplex-transport-worker';
import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import { providerWorkerAttachment } from '@typeport/duplex-provider-driver-worker';
import { HandshakeDenial } from '@typeport/duplex-provider';
import { SecurityRole } from '@typeport/duplex-security';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { Calculation, Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { Credentials, MemberChannel } from '@typeport/duplex-test-support/fixtures/login.client';
import { Denial, ServiceChannel, Session } from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  ack,
  CONNECTION,
  createBatch,
  HEALTH_CHECK,
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { Collector } from '@typeport/duplex-test-support/collector';
import { encode, encodeBody } from '@typeport/duplex-test-support/harness/frames';
import {
  CLIENT_IDENTITY,
  createIdentifiedSecurity,
  PROVIDER_IDENTITY
} from '@typeport/duplex-test-support/harness/security';

describe('monitoring logger contract', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  it('should only record a close for the registered channel after a duplicate attempt', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { logger: createEventLog({ level: LogLevel.Information, capacity: 8 }) });
    const reader = takeLogReader(transport)!;
    const user = new UserChannel(transport, NO_CHECKS);

    await settle();
    expect(() => new UserChannel(transport, NO_CHECKS)).toThrow('already has a Client');
    expect(reader.read()).toEqual([]);
    user.close();
    expect(reader.read()).toMatchObject([{ kind: LogEventKind.ChannelClosure, reason: ErrorCode.ClosedChannel }]);
    driver.disconnect();
  });

  it('should evict oldest events with exact lost count and sequence gaps at capacity two', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, {
      logger: createEventLog({ level: LogLevel.Information, capacity: 2 })
    });
    const calculator = new CalculatorChannel(transport, HEALTH_CHECK);

    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open()); // Event 1: sessionActivated
    await settle();

    // Miss health checks -> Event 2: healthUnhealthy
    vi.advanceTimersByTime(400);
    // Recover health -> Event 3: healthRecovered
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Pong });
    // Close transport -> Event 4: channelClosed, Event 5: transportError (evicts earlier events)
    driver.disconnect();

    // No reader taken until after end!
    const reader = takeLogReader(transport)!;

    expect(takeLogReader(transport)).toBeUndefined();
    expect(reader.isEnded).toBe(true);
    expect(reader.endDetails).toEqual({ reason: ErrorCode.ConnectionLoss, failureCategory: undefined });

    const events = reader.read(16);

    expect(events).toHaveLength(2);
    expect(events[0]!.sequence).toBe(4);
    expect(events[0]!.kind).toBe(LogEventKind.ChannelClosure);
    expect(events[1]!.sequence).toBe(5);
    expect(events[1]!.kind).toBe(LogEventKind.TransportError);
    expect(events[1]!.reason).toBe(ErrorCode.ConnectionLoss);
    expect(reader.lostEvents).toBe(3);
    expect(reader.unreadCount).toBe(0);
    expect(calculator.closeReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should preserve end details when level excludes normal transport end', async () => {
    let rawReceiver!: { handleDisconnect(reason?: ErrorCode): void };
    const captureDriver = new (class extends MemoryDriver {
      override open(receiver: { handleDisconnect(reason?: ErrorCode): void; receive(batch: Uint8Array): void }) {
        rawReceiver = receiver;

        return super.open(receiver);
      }
    })();

    const transport = startTransport(captureDriver, {
      logger: createEventLog({ level: LogLevel.Warning, capacity: 8 })
    });
    const reader = takeLogReader(transport)!;

    new UserChannel(transport, NO_CHECKS);
    await settle();

    rawReceiver.handleDisconnect(ErrorCode.ClosedChannel);

    // Warning level filtered out normal transportEnded (information), but end details stays readable!
    expect(reader.read(16)).toEqual([]);
    expect(reader.isEnded).toBe(true);
    expect(reader.endDetails).toEqual({ reason: ErrorCode.ClosedChannel, failureCategory: undefined });
  });

  it('should log handshake refusal and handshake failure without leaking payloads or secrets', async () => {
    const link = new MemoryLink();
    const clientTransport = startTransport(link.client, {
      scheduler: link.scheduler,
      logger: createEventLog({ level: LogLevel.Information, capacity: 16 })
    });
    const providerTransport = startTransport(link.provider, {
      scheduler: link.scheduler,
      logger: createEventLog({ level: LogLevel.Information, capacity: 16 })
    });
    const clientLog = takeLogReader(clientTransport)!;
    const providerLog = takeLogReader(providerTransport)!;

    const secretToken = 'super-secret-token-9999';

    new MemberChannel(clientTransport, { ...NO_CHECKS, open: new Credentials({ user: 'alice', token: secretToken }) });
    new ServiceChannel(providerTransport, {
      ...NO_CHECKS,
      handshakeHandlers: [
        {
          routeHandshake(): Session {
            throw HandshakeDenial.create(Denial.WrongToken);
          }
        }
      ]
    });

    for (let round = 0; round < 6; round++) {
      link.deliver();
      await settle();
    }

    const clientEvents = clientLog.read(16);
    const providerEvents = providerLog.read(16);

    expect(clientEvents).toHaveLength(1);
    expect(clientEvents[0]!.kind).toBe(LogEventKind.HandshakeFailure);
    expect(clientEvents[0]!.level).toBe(LogLevel.Warning);
    expect(clientEvents[0]!.reason).toBe(ErrorCode.Denial);

    expect(providerEvents).toHaveLength(1);
    expect(providerEvents[0]!.kind).toBe(LogEventKind.HandshakeRefusal);
    expect(providerEvents[0]!.level).toBe(LogLevel.Warning);
    expect(providerEvents[0]!.reason).toBe(ErrorCode.Denial);

    // Redaction check: zero sensitive strings, zero credentials, zero refusal payloads.
    const serialized = JSON.stringify({ clientEvents, providerEvents });

    expect(serialized).not.toContain(secretToken);
    expect(serialized).not.toContain('alice');
    expect(serialized).not.toContain('WrongToken');
  });

  it('should not log replayed controls incompatible probes or busy replies', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { logger: createEventLog({ level: LogLevel.Information, capacity: 32 }) });
    const reader = takeLogReader(transport)!;
    const calculator = new CalculatorChannel(transport, NO_CHECKS);

    await settle();

    // Incompatible version probe without a pending decision -> no event!
    driver.deliver(Role.Provider, NO_CONNECTION, {
      kind: FrameKind.Open,
      id: 10,
      core: CORE,
      protocol: { major: 99, minor: 0 },
      fingerprint: 0,
      payload: new Uint8Array(0)
    });
    await settle();
    expect(reader.read(16)).toEqual([]);

    // Accept Open(1) -> 1 sessionActivated event.
    driver.deliver(Role.Provider, NO_CONNECTION, open(1));
    await settle();
    expect(reader.read(16).map((e) => e.kind)).toEqual([LogEventKind.SessionActivation]);

    // Replayed Open(1) (cached Ack replay) -> no event!
    driver.deliver(Role.Provider, NO_CONNECTION, open(1));
    // Competing Open(2) (Busy reply) -> no event!
    driver.deliver(Role.Provider, NO_CONNECTION, open(2));
    await settle();
    expect(reader.read(16)).toEqual([]);

    // Provider relisten -> sessionEnded, then new Open(3) -> sessionActivated (sequence 2).
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.Timeout });
    await settle();
    driver.deliver(Role.Provider, NO_CONNECTION, open(3));
    await settle();

    const events = reader.read(16);

    expect(events.map((e) => [e.kind, e.sessionSequence, e.reason])).toEqual([
      [LogEventKind.SessionEnd, 1, ErrorCode.Timeout],
      [LogEventKind.SessionActivation, 2, undefined]
    ]);
    expect(calculator.connection).toBeDefined();
  });

  it('should log security failure category and keep bounded storage under sustained malformed traffic', async () => {
    const link = new MemoryLink();
    const clientTransport = startTransport(link.client, {
      scheduler: link.scheduler,
      security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY),
      metrics: collectTransportMetrics,
      logger: createEventLog({ level: LogLevel.Warning, capacity: 4 })
    });
    const providerTransport = startTransport(link.provider, {
      scheduler: link.scheduler,
      security: createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY),
      metrics: collectTransportMetrics,
      logger: createEventLog({ level: LogLevel.Warning, capacity: 4 })
    });
    const providerLog = takeLogReader(providerTransport)!;

    new UserChannel(clientTransport, NO_CHECKS);
    new CalculatorChannel(providerTransport, NO_CHECKS);
    link.deliver();

    // Tamper with ciphertext -> security failure category!
    link.provider.receiver!.receive(new Uint8Array([0xff, 0x01, 0x02, 0x03, 0x04]));

    const events = providerLog.read(16);

    expect(events).toHaveLength(1);
    expect(events[0]!.kind).toBe(LogEventKind.TransportError);
    expect(events[0]!.reason).toBe(ErrorCode.Insecure);
    expect(events[0]!.failureCategory).toBe(FailureCategory.Security);

    // Sustained malformed traffic on a plain transport keeps fixed log storage (zero warning spam per bad batch!).
    const plainDriver = new MemoryDriver();
    const plainTransport = startTransport(plainDriver, {
      metrics: collectTransportMetrics,
      logger: createEventLog({ level: LogLevel.Warning, capacity: 4 })
    });
    const plainMetrics = getTransportMetrics(plainTransport)!;
    const plainLog = takeLogReader(plainTransport)!;
    const plainCalc = new CalculatorChannel(plainTransport, NO_CHECKS);

    await settle();
    plainDriver.deliver(Role.Provider, NO_CONNECTION, open());
    await settle();

    for (let index = 0; index < 200; index++) plainDriver.dispatch(new Uint8Array([0x01, 0x00]));

    expect(plainMetrics.read().invalidBatches).toBe(200);
    expect(plainLog.unreadCount).toBe(0);
    expect(plainLog.lostEvents).toBe(0);

    // Other traffic on same transport still makes progress!
    plainDriver.dispatch(
      encode(
        createBatch(Role.Client, CONNECTION, {
          kind: FrameKind.Message,
          typeId: Log.id,
          id: undefined,
          body: encodeBody(new Log({ text: 'still-alive' }))
        })
      )
    );
    await settle();
    expect(plainCalc.connection).toBe(CONNECTION);

    // Encrypted relay wire comparison with monitoring on vs off.
    const runRelay = async (withMonitoring: boolean) => {
      const pairPorts = new MessageChannel();
      const relayPorts = new MessageChannel();
      const observedBytes: number[] = [];

      pairPorts.port1.addEventListener('message', ({ data }) => {
        if (!(data instanceof Uint8Array)) return;
        observedBytes.push(data.byteLength);
      });

      const opts = withMonitoring
        ? {
            metrics: collectTransportMetrics,
            logger: createEventLog({ level: LogLevel.Information as const, capacity: 16 })
          }
        : {};
      const tClient = startTransport(new PortDriver(pairPorts.port1, [clientWorkerAttachment]), {
        ...opts,
        security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY)
      });
      const tRelay = startTransport(new PortDriver(pairPorts.port2, [providerWorkerAttachment]), {
        ...opts,
        security: createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY)
      });
      const relay = Relay.attach(tRelay, Calculation.channelId, Role.Provider);
      const tDest = startTransport(new PortDriver(relay.port, [providerWorkerAttachment]), opts);
      const user = new UserChannel(tClient, NO_CHECKS);
      const calc = new CalculatorChannel(tDest, NO_CHECKS);

      await settle();
      relay.close(ErrorCode.ClosedChannel);
      user.close();
      calc.close();
      pairPorts.port1.close();
      pairPorts.port2.close();
      relayPorts.port1.close();
      relayPorts.port2.close();

      return observedBytes;
    };

    expect(await runRelay(true)).toEqual(await runRelay(false));
  });

  it('should detach the reader of a collected transport that did not end', async () => {
    vi.useRealTimers();

    const collector = new Collector();
    const createReader = (isEnded: boolean): LogReader => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver, { logger: createEventLog() });

      if (isEnded) {
        new UserChannel(transport, NO_CHECKS);
        driver.disconnect();
      }

      return takeLogReader(transport)!;
    };

    const readers = [createReader(false), createReader(true)];

    expect(readers.map((reader) => reader.isDetached)).toEqual([false, false]);
    await collector.collect();
    expect(readers.map((reader) => reader.isDetached)).toEqual([true, false]);
    expect(readers.map((reader) => reader.isEnded)).toEqual([false, true]);
  });

  it('should log synchronous install then close as two ordered records', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver, { logger: createEventLog({ level: LogLevel.Information, capacity: 8 }) });
    const reader = takeLogReader(transport)!;
    const user = new UserChannel(transport, NO_CHECKS);
    let ackCallbackRan = false;

    user.subscribeAck(() => {
      ackCallbackRan = true;
    });

    await settle();
    user.send(new Log({ text: 'close-on-flush' }));

    // Close synchronously inside handleConnect (when flushQueue checks capacity) before subscribeAck runs.
    const spy = vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
      user.close(ErrorCode.ClosedChannel);

      return 0;
    });

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    await settle();
    spy.mockRestore();

    const events = reader.read(16);

    expect(ackCallbackRan).toBe(false);
    expect(events.map((event) => [event.sequence, event.kind])).toEqual([
      [1, LogEventKind.SessionActivation],
      [2, LogEventKind.ChannelClosure]
    ]);
  });
});
