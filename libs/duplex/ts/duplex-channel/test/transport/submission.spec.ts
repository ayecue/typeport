import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { Security, SecurityRole } from '@typeport/duplex-security';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Submission, SubmissionKind, WriteCompletion } from '@typeport/duplex-transport';
import { RelayRegistration } from '@typeport/duplex-transport/relay';
import { SecurityLevel, CORE, ErrorCode, Role } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Login } from '@typeport/duplex-test-support/fixtures/login.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  Adder,
  addFrame,
  CONNECTION,
  createConnectedClient,
  createProvider,
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createRelayPingBatch } from '../support/transport/batches.js';
import { UntrackedMemoryDriver } from '../support/transport/drivers.js';
import { REPLY, START } from '../support/transport/handshake.js';
import { attachWaitingEndpoint } from '../support/transport/output.js';
import { createStubFactory } from '../support/transport/security.js';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('RecordSubmission and driver submit contract', () => {
  it('should assign monotonic sequences and ignore duplicate for a after b starts', async () => {
    const driver = new MemoryDriver();
    const sequences: number[] = [];

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      sequences.push(sequence!);
      driver.postedBatches.push(batch);

      return Submission.PENDING;
    });

    const transport = startTransport(driver);
    const relay = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const events: unknown[] = [];

    relay.port.onmessage = ({ data }) => events.push(data);
    try {
      relay.port.postMessage(createRelayPingBatch(FrameKind.Ping));
      await vi.waitFor(() => expect(sequences).toEqual([1]));

      driver.completeWrite(1);
      await vi.waitFor(() => expect(events).toEqual(['duplex:received']));

      relay.port.postMessage(createRelayPingBatch(FrameKind.Pong));
      await vi.waitFor(() => expect(sequences).toEqual([1, 2]));

      driver.completeWrite(1);
      await waitForSettlement();
      expect(events).toEqual(['duplex:received']);
      expect(transport.endReason).toBeUndefined();

      driver.completeWrite(2);
      await vi.waitFor(() => expect(events).toEqual(['duplex:received', 'duplex:received']));
    } finally {
      relay.close(ErrorCode.ClosedChannel);
      relay.port.close();
      driver.disconnect();
    }
  });

  it('should end transport on premature completion', async () => {
    const { transport, driver, user } = await createConnectedClient();

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      driver.postedBatches.push(batch);
      driver.completeWrite(sequence!);

      return Submission.PENDING;
    });

    user.send(new client.Log({ text: 'premature' }));
    await settle();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(user.closeReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should end transport on premature completion during handshake submit', () => {
    const driver = new MemoryDriver();

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      driver.postedBatches.push(batch);
      driver.completeWrite(sequence!);

      return Submission.PENDING;
    });

    const transport = startTransport(driver, { security: new Security({ role: SecurityRole.Initiator }) });

    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(driver.postedBatches).toHaveLength(1);
  });

  it('should ignore stale completion arriving during a later submit', async () => {
    const { transport, driver, user } = await createConnectedClient();
    const submit = driver.submit.bind(driver);
    let firstSequence = 0;

    vi.spyOn(driver, 'submit')
      .mockImplementationOnce((batch, sequence) => {
        firstSequence = sequence!;

        return submit(batch, sequence);
      })
      .mockImplementationOnce((batch, sequence) => {
        driver.completeWrite(firstSequence);

        return submit(batch, sequence);
      });

    user.sendPrompt(new client.Log({ text: 'first' }));
    user.sendPrompt(new client.Log({ text: 'second' }));
    await settle();
    expect(transport.endReason).toBeUndefined();
    driver.disconnect();
  });

  it('should allow synchronous reply without starting a second submission', async () => {
    const { driver, calculator } = await createProvider();
    const submit = driver.submit.bind(driver);
    let activeDepth = 0;
    let maxDepth = 0;

    calculator.use(new Adder());
    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      activeDepth++;
      maxDepth = Math.max(maxDepth, activeDepth);
      try {
        const outcome = submit(batch, sequence);

        if (driver.postedBatches.length === 1) driver.deliver(Role.Provider, CONNECTION, addFrame(1, 2n, 3n));

        return outcome;
      } finally {
        activeDepth--;
      }
    });

    driver.deliver(Role.Provider, 0, {
      kind: FrameKind.Open,
      id: 7,
      core: CORE,
      protocol: client.Calculation.version,
      fingerprint: client.Calculation.versions[client.Calculation.version.minor]!.fingerprint,
      payload: new Uint8Array(0)
    });
    await waitForSettlement();
    expect(maxDepth).toBe(1);
    expect(driver.take().flatMap((batch) => batch.frames)).toMatchObject([
      { kind: FrameKind.Ack },
      { kind: FrameKind.ResponseEnd, id: 1 }
    ]);
    driver.disconnect();
  });

  it('should queue synchronous handshake reply without reentering submit', () => {
    const clientDriver = new MemoryDriver();
    const providerDriver = new MemoryDriver();
    const submitClient = clientDriver.submit.bind(clientDriver);
    const submitProvider = providerDriver.submit.bind(providerDriver);
    let activeDepth = 0;
    let maxDepth = 0;

    vi.spyOn(clientDriver, 'submit').mockImplementation((batch, sequence) => {
      activeDepth++;
      maxDepth = Math.max(maxDepth, activeDepth);
      try {
        const outcome = submitClient(batch, sequence);

        providerDriver.dispatch(batch);

        return outcome;
      } finally {
        activeDepth--;
      }
    });
    vi.spyOn(providerDriver, 'submit').mockImplementation((batch, sequence) => {
      const outcome = submitProvider(batch, sequence);

      clientDriver.dispatch(batch);

      return outcome;
    });

    const providerTransport = startTransport(providerDriver, {
      security: new Security({ role: SecurityRole.Responder })
    });
    const clientTransport = startTransport(clientDriver, {
      security: new Security({ role: SecurityRole.Initiator })
    });

    expect(maxDepth).toBe(1);
    expect(clientTransport.endReason).toBeUndefined();
    expect(providerTransport.endReason).toBeUndefined();
    expect(clientDriver.postedBatches).toHaveLength(2);
    expect(providerDriver.postedBatches).toHaveLength(1);
    clientDriver.disconnect();
    providerDriver.disconnect();
  });

  it('should let nested disconnect win over submission outcome', async () => {
    for (const returned of [Submission.COMPLETE, Submission.PENDING, Submission.fail(ErrorCode.Overload)]) {
      const { transport, driver, user } = await createConnectedClient();

      vi.spyOn(driver, 'submit').mockImplementation(() => {
        driver.disconnect();

        return returned;
      });
      user.sendPrompt(new client.Log({ text: 'disconnecting' }));
      expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
      expect(user.closeReason).toBe(ErrorCode.ConnectionLoss);
    }
  });

  it('should preserve explicit failure reason without retrying', async () => {
    const { transport, driver, user } = await createConnectedClient();
    const submit = vi.spyOn(driver, 'submit').mockReturnValue(Submission.fail(ErrorCode.Overload));

    user.sendPrompt(new client.Log({ text: 'too-large' }));
    await settle();
    expect(submit).toHaveBeenCalledOnce();
    expect(transport.endReason).toBe(ErrorCode.Overload);
    expect(user.closeReason).toBe(ErrorCode.Overload);
  });

  it('should end transport without retry when submit throws or violates declared mode', async () => {
    const { driver: throwingDriver, transport: throwingTransport, user: throwingUser } = await createConnectedClient();
    const throwingSubmit = vi.spyOn(throwingDriver, 'submit').mockImplementation(() => {
      throw new Error('driver crash');
    });

    throwingUser.sendPrompt(new client.Log({ text: 'boom' }));
    await settle();
    expect(throwingSubmit).toHaveBeenCalledOnce();
    expect(throwingTransport.endReason).toBe(ErrorCode.ConnectionLoss);

    const { driver: trackedDriver, transport: trackedTransport, user: trackedUser } = await createConnectedClient();

    vi.spyOn(trackedDriver, 'submit').mockReturnValue(Submission.UNTRACKED);
    trackedUser.sendPrompt(new client.Log({ text: 'wrong-mode' }));
    await settle();
    expect(trackedTransport.endReason).toBe(ErrorCode.ConnectionLoss);

    const untrackedDriver = new UntrackedMemoryDriver();
    const untrackedTransport = startTransport(untrackedDriver);
    const untrackedUser = new client.UserChannel(untrackedTransport, NO_CHECKS);

    vi.spyOn(untrackedDriver, 'submit').mockReturnValue(Submission.PENDING);
    await settle();
    expect(untrackedTransport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(untrackedUser.closeReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should allow ordinary traffic on untracked drivers and reject drain and relay', async () => {
    const clientDriver = new UntrackedMemoryDriver();
    const providerDriver = new UntrackedMemoryDriver();

    vi.spyOn(clientDriver, 'submit').mockImplementation((batch) => {
      queueMicrotask(() => providerDriver.receive(batch));

      return Submission.UNTRACKED;
    });
    vi.spyOn(providerDriver, 'submit').mockImplementation((batch) => {
      queueMicrotask(() => clientDriver.receive(batch));

      return Submission.UNTRACKED;
    });

    const clientTransport = startTransport(clientDriver);
    const providerTransport = startTransport(providerDriver);

    expect(clientDriver.writeCompletion).toBe(WriteCompletion.Untracked);
    expect(() => Relay.attach(clientTransport, client.Calculation.channelId, Role.Client)).toThrow(TypeError);
    await expect(clientTransport.drain()).rejects.toThrow(TypeError);

    new provider.CalculatorChannel(providerTransport, NO_CHECKS).use(new Adder());

    const user = new client.UserChannel(clientTransport, NO_CHECKS);

    await expect(user.send(new client.Add({ a: 2n, b: 5n }))).resolves.toBe(7n);
    clientDriver.disconnect();
    providerDriver.disconnect();
  });

  it('should not acknowledge a queued relay before its reentrant submission completes', async () => {
    const driver = new MemoryDriver();
    const sequences: number[] = [];

    vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
      sequences.push(sequence);
      driver.postedBatches.push(batch);

      return Submission.PENDING;
    });

    const scheduler = new TurnScheduler();
    const transport = startTransport(driver, { scheduler, metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;
    const forward = vi.spyOn(RelayRegistration.prototype, 'forward');
    const relayA = Relay.attach(transport, client.Calculation.channelId, Role.Provider);
    const relayB = Relay.attach(transport, Login.channelId, Role.Provider);
    const eventsA: unknown[] = [];
    const eventsB: unknown[] = [];

    relayA.port.onmessage = ({ data }) => eventsA.push(data);
    relayB.port.onmessage = ({ data }) => eventsB.push(data);
    try {
      relayA.port.postMessage(createRelayPingBatch(FrameKind.Ping, client.Calculation.channelId, undefined));
      await vi.waitFor(() => expect(forward).toHaveBeenCalledOnce());
      scheduler.drainDeferred();
      expect(sequences).toEqual([1]);
      expect(metrics.read().orderedBytes).toBe(0);

      relayB.port.postMessage(createRelayPingBatch(FrameKind.Ping, Login.channelId, 1));
      await vi.waitFor(() => expect(metrics.read().orderedBytes).toBeGreaterThan(0));
      scheduler.drainDeferred();
      expect(sequences).toEqual([1]);

      // The scheduler holds deferred turns back, so only the completion of a record can resume this endpoint.
      const resumeWrites = attachWaitingEndpoint(transport);

      relayA.close(ErrorCode.ClosedChannel);
      driver.completeWrite(1);
      await waitForSettlement();

      expect(sequences).toEqual([1, 2]);
      expect(eventsA).toEqual([['duplex:disconnected', ErrorCode.ClosedChannel]]);
      expect(eventsB).toEqual([]);
      expect(resumeWrites).not.toHaveBeenCalled();

      driver.completeWrite(2);
      await vi.waitFor(() => expect(eventsB).toEqual(['duplex:received']));
      expect(resumeWrites).toHaveBeenCalledOnce();
    } finally {
      relayB.close(ErrorCode.ClosedChannel);
      relayA.port.close();
      relayB.port.close();
      driver.disconnect();
    }
  });

  it('should preserve synchronous disconnect over malformed submit outcome or throwing getter', () => {
    const scenarios: readonly ((disconnect: () => void) => unknown)[] = [
      (disconnect) => {
        disconnect();

        return undefined;
      },
      (disconnect) => ({
        get kind(): SubmissionKind {
          disconnect();
          throw new Error('getter after disconnect');
        }
      }),
      (disconnect) => ({
        kind: SubmissionKind.Failure,
        get reason(): ErrorCode {
          disconnect();

          return 999 as ErrorCode;
        }
      })
    ];

    for (const produceOutcome of scenarios) {
      const driver = new UntrackedMemoryDriver();
      const transport = startTransport(driver, {
        security: createStubFactory(SecurityLevel.Encrypted, false, { repliesToHandshake: true })
      });
      const user = new client.UserChannel(transport, NO_CHECKS);
      const disconnect = (): void => driver.disconnect(ErrorCode.Panic);
      const submit = vi.fn((_batch: Uint8Array) => produceOutcome(disconnect));

      driver.submit = submit as unknown as UntrackedMemoryDriver['submit'];
      driver.receive(START);
      expect(submit.mock.calls.map(([batch]) => batch)).toEqual([REPLY]);
      expect(transport.endReason).toBe(ErrorCode.Panic);
      expect(user.closeReason).toBe(ErrorCode.Panic);
    }
  });
});
