import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { VersionConflict, VersionSubject } from '@typeport/duplex-client';
import { SecurityRole } from '@typeport/duplex-security';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ConnectionStateKind } from '../../../src/index.js';
import { ErrorCode } from '@typeport/duplex-core';
import { Transport, type Receiver } from '@typeport/duplex-transport';
import {
  CLIENT_IDENTITY,
  createIdentifiedSecurity,
  decodeHex,
  fixtures,
  PROVIDER_IDENTITY
} from '@typeport/duplex-test-support/harness/security';
import {
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createCalculatorOpenBatch, createVaultOpenBatch, RecordingKeeperRouter } from '../../support/role-tests.js';
import { SchedulerOperation, FailingScheduler, TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { ReentrantDriver } from '../../support/startup.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as asker from '@typeport/duplex-test-support/fixtures/vault.client';
import * as vault from '@typeport/duplex-test-support/fixtures/vault.provider';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('security check before routability', () => {
  it('should own an ineligible route until the scheduled close without opening a reader', async () => {
    const driver = new ReentrantDriver();
    const scheduler = new TurnScheduler();
    const owner = Transport.prepare(driver, { scheduler, metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(owner.transport)!;
    const keeper = new vault.KeeperChannel(owner.transport);

    expect(metrics.read().attachedChannels).toBe(1);
    expect(() => new vault.KeeperChannel(owner.transport)).toThrow(TypeError);
    expect(scheduler.deferredTasks).toHaveLength(0);
    owner.start();
    expect(driver.openCount).toBe(0);
    expect(() => new vault.KeeperChannel(owner.transport)).toThrow(TypeError);
    expect(scheduler.deferredTasks).toHaveLength(1);
    scheduler.drainDeferred();
    await expect(keeper.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(metrics.read().attachedChannels).toBe(0);
    expect(scheduler.timerCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);

    const replacement = new vault.KeeperChannel(owner.transport);

    owner.transport.closeAll(ErrorCode.Timeout);
    await expect(replacement.closeEvent).resolves.toBe(ErrorCode.Timeout);
    scheduler.drainDeferred();
    expect(replacement.closeReason).toBe(ErrorCode.Timeout);
    expect(metrics.read().attachedChannels).toBe(0);
    owner.dispose();
  });

  it.each(['dispose', 'disconnect', 'failure'])(
    'should settle a reserved ineligible channel before scheduler drain on %s',
    async (step) => {
      const driver = new ReentrantDriver();
      const scheduler = new TurnScheduler();
      const owner = Transport.prepare(driver, { scheduler });
      const keeper = new vault.KeeperChannel(owner.transport);
      const reasons: ErrorCode[] = [];

      keeper.subscribeClose(({ reason }) => reasons.push(reason));
      new provider.CalculatorChannel(owner.transport, NO_CHECKS);
      driver.handleOpen = (receiver) => {
        receiver.receive(createVaultOpenBatch(55));
        if (step === 'disconnect') receiver.handleDisconnect(ErrorCode.Overload);
        if (step === 'failure') throw new Error('failed opening');
      };

      if (step === 'failure') expect(() => owner.start()).toThrow('failed opening');
      else owner.start();
      if (step === 'dispose') owner.dispose();
      expect(keeper.closeReason).toBe(owner.transport.endReason);
      await expect(keeper.closeEvent).resolves.toBe(owner.transport.endReason);
      scheduler.drainDeferred();
      expect(reasons).toEqual([owner.transport.endReason]);
      expect(scheduler.timerCount).toBe(0);
      expect(driver.postedBatches).toEqual([]);
    }
  );

  it('should release the route if scheduling its security failure throws', async () => {
    const driver = new ReentrantDriver();
    const scheduler = new FailingScheduler();
    const transport = startTransport(driver, { scheduler, metrics: collectTransportMetrics });

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => scheduler.deferredTasks.push(task);
    expect(() => new vault.KeeperChannel(transport)).toThrow(scheduler.failure);
    expect(getTransportMetrics(transport)!.read().attachedChannels).toBe(0);

    const keeper = new vault.KeeperChannel(transport);

    scheduler.runCycle();
    expect(keeper.closeReason).toBeUndefined();
    scheduler.drainDeferred();
    await expect(keeper.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(driver.openCount).toBe(0);
    expect(scheduler.timerCount).toBe(0);
  });

  it('should keep an incompatible endpoint inert for an early open on an existing transport', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);
    const keeperRouter = new RecordingKeeperRouter();
    const keeper = new vault.KeeperChannel(transport, { ...NO_CHECKS, routers: [keeperRouter] });
    const events: string[] = [];

    keeper.subscribeHandshake(() => events.push('handshake'));
    keeper.subscribeAck(() => events.push('ack'));
    keeper.subscribeClose(({ reason }) => events.push(`close:${ErrorCode[reason]}`));

    driver.dispatch(createVaultOpenBatch(77));
    driver.dispatch(createCalculatorOpenBatch(88));

    expect(keeper.connection).toBeUndefined();
    expect(keeperRouter.requests).toEqual([]);
    expect(calculator.connection).toBeDefined();

    await settle();

    expect(events).toEqual(['close:Insecure']);
    await expect(keeper.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(keeperRouter.requests).toEqual([]);
    expect(
      driver
        .take()
        .filter((batch) => batch.channel === vault.Vault.channelId)
        .flatMap((batch) => batch.frames)
    ).toEqual([]);
    expect(calculator.state.kind).toBe(ConnectionStateKind.Active);
    calculator.close();
  });

  it('should not route an open delivered synchronously inside driver open when security is missing', async () => {
    const driver = new MemoryDriver();
    const originalOpen = driver.open.bind(driver);
    let deliveredDuringOpen = false;

    driver.open = (receiver: Receiver) => {
      const unsubscribe = originalOpen(receiver);

      if (!deliveredDuringOpen) {
        deliveredDuringOpen = true;
        receiver.receive(createVaultOpenBatch(55));
      }

      return unsubscribe;
    };

    const transport = startTransport(driver);
    const keeperRouter = new RecordingKeeperRouter();
    const keeper = new vault.KeeperChannel(transport, { ...NO_CHECKS, routers: [keeperRouter] });
    const closeReasons: ErrorCode[] = [];

    keeper.subscribeClose(({ reason }) => closeReasons.push(reason));

    expect(deliveredDuringOpen).toBe(false);
    expect(keeper.connection).toBeUndefined();

    await settle();

    expect(closeReasons).toEqual([ErrorCode.Insecure]);
    await expect(keeper.closeEvent).resolves.toBe(ErrorCode.Insecure);
    expect(keeperRouter.requests).toEqual([]);
    expect(driver.take()).toEqual([]);
  });

  it('should accept an early open inside driver open when transport matches security requirements', async () => {
    const driver = new MemoryDriver();
    const originalOpen = driver.open.bind(driver);
    let deliveredDuringOpen = false;

    driver.open = (receiver: Receiver) => {
      const unsubscribe = originalOpen(receiver);

      if (!deliveredDuringOpen) {
        deliveredDuringOpen = true;
        receiver.receive(createCalculatorOpenBatch(99));
      }

      return unsubscribe;
    };

    const transport = startTransport(driver);
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);

    expect(deliveredDuringOpen).toBe(true);
    expect(calculator.connection).toBeDefined();

    await settle();
    expect(driver.take().flatMap((batch) => batch.frames.map((frame) => frame.kind))).toContain(FrameKind.Ack);
    calculator.close();
  });

  it('should complete vault requests over a matching secure transport', async () => {
    const link = new MemoryLink();
    const clientSecurity = createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, true);
    const providerSecurity = createIdentifiedSecurity(SecurityRole.Responder, PROVIDER_IDENTITY, CLIENT_IDENTITY, true);
    const clientTransport = startTransport(link.client, { scheduler: link.scheduler, security: clientSecurity });
    const providerTransport = startTransport(link.provider, { scheduler: link.scheduler, security: providerSecurity });
    const keeperRouter = new RecordingKeeperRouter();
    const keeper = new vault.KeeperChannel(providerTransport, { ...NO_CHECKS, routers: [keeperRouter] });
    const clientChannel = new asker.AskerChannel(clientTransport, NO_CHECKS);

    const reply = clientChannel.send(new asker.Reveal({ name: 'key' }));

    link.deliver();
    await expect(reply).resolves.toBe('secret:key');
    expect(keeperRouter.requests).toEqual(['key']);
    clientChannel.close();
    keeper.close();
  });
});

describe('secure handshake with another core major', () => {
  it('should report an older provider core when the handshake fails', () => {
    const link = new MemoryLink();
    const transport = startTransport(link.client, {
      security: createIdentifiedSecurity(SecurityRole.Initiator, CLIENT_IDENTITY, PROVIDER_IDENTITY, true),
      scheduler: link.scheduler
    });
    const user = new client.UserChannel(transport, NO_CHECKS);

    link.deliver();

    const sentCount = link.deliveredBatches.length;

    link.client.receiver!.receive(decodeHex(fixtures.core1SecureSecond!));
    link.deliver();

    expect(transport.endReason).toBe(ErrorCode.VersionMismatch);
    expect(user.state).toMatchObject({
      kind: ConnectionStateKind.Failure,
      reason: ErrorCode.VersionMismatch,
      versionRefusal: {
        subject: VersionSubject.Core,
        conflict: VersionConflict.OlderProvider,
        provider: { major: 1, minor: 0 },
        isProviderUpdate: true
      }
    });
    expect(link.deliveredBatches).toHaveLength(sentCount);
  });
});
