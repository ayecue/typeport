import { startTransport } from '../../support/transport.js';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { SecurityRole } from '@typeport/duplex-security';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ConnectionStateKind } from '../../../src/index.js';
import { ErrorCode } from '@typeport/duplex-core';
import { Transport, type Receiver } from '@typeport/duplex-transport';
import {
  CLIENT_IDENTITY,
  createIdentifiedSecurity,
  PROVIDER_IDENTITY
} from '../../../../duplex-security/test/support/security.js';
import {
  MemoryDriver,
  MemoryLink,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../../support/channel.js';
import { createCalculatorOpenBatch, createVaultOpenBatch, RecordingKeeperRouter } from '../../support/role-tests.js';
import { FailingScheduler, TurnScheduler } from '../../../../duplex-transport/test/support/scheduler.js';
import { ReentrantDriver } from '../../support/startup.js';
import * as provider from '../../calculator.provider.generated.js';
import * as asker from '../../vault.client.generated.js';
import * as vault from '../../vault.provider.generated.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('security check before routability', () => {
  it('should_own_an_ineligible_route_until_the_scheduled_close_without_opening_a_reader', async () => {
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
    'should_settle_a_reserved_ineligible_channel_before_scheduler_drain_on_%s',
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

  it('should_release_the_route_if_scheduling_its_security_failure_throws', async () => {
    const driver = new ReentrantDriver();
    const scheduler = new FailingScheduler();
    const transport = startTransport(driver, { scheduler, metrics: collectTransportMetrics });

    scheduler.failsNext = 'defer';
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

  it('should_keep_an_incompatible_endpoint_inert_for_an_early_open_on_an_existing_transport', async () => {
    const driver = new MemoryDriver();
    const transport = startTransport(driver);
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);
    const keeperRouter = new RecordingKeeperRouter();
    const keeper = new vault.KeeperChannel(transport, { ...NO_CHECKS, routers: [keeperRouter] });
    const events: string[] = [];

    keeper.subscribeOpen(() => events.push('open'));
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

  it('should_not_route_an_open_delivered_synchronously_inside_driver_open_when_security_is_missing', async () => {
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

  it('should_accept_an_early_open_inside_driver_open_when_transport_matches_security_requirements', async () => {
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

  it('should_complete_vault_requests_over_a_matching_secure_transport', async () => {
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
