import { Relay } from '@typeport/duplex-relay';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Capabilities, ErrorCode, Role } from '@typeport/duplex-core';
import { Submission, Transport } from '@typeport/duplex-transport';
import { UserChannel } from '../calculator.client.generated.js';
import { CalculatorChannel } from '../calculator.provider.generated.js';
import {
  CHANNEL,
  CONNECTION,
  HEALTH_CHECK,
  NO_CHECKS,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { Login, ServiceChannel } from '../login.provider.generated.js';
import { encode } from '../support/frames.js';
import { LoginProvider } from '../support/login-provider.js';
import { createCalculatorOpenBatch } from '../support/role-tests.js';
import { TurnScheduler } from '../../../duplex-transport/test/support/scheduler.js';
import { IdleDriver, ReentrantDriver } from '../support/startup.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('prepared transports', () => {
  it.each([
    { reason: ErrorCode.VersionMismatch, blocked: false },
    { reason: ErrorCode.MalformedMessage, blocked: false },
    { reason: ErrorCode.VersionMismatch, blocked: true },
    { reason: ErrorCode.MalformedMessage, blocked: true }
  ])('should_listen_after_an_early_refusal ($reason, blocked: $blocked)', async ({ reason, blocked }) => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const service = new ServiceChannel(owner.transport, NO_CHECKS);
    const open = LoginProvider.createOpen(7);
    const invalid =
      reason === ErrorCode.VersionMismatch
        ? { ...open, fingerprint: open.fingerprint + 1 }
        : { ...open, payload: new Uint8Array() };

    driver.handleOpen = (receiver) => {
      if (blocked) driver.queuedBytes = 16 * 1024 * 1024;
      receiver.receive(
        encode({
          from: Role.Client,
          channel: Login.channelId,
          connection: NO_CONNECTION,
          frames: blocked ? [invalid, invalid] : [invalid]
        })
      );
    };

    owner.start();
    scheduler.drainDeferred();
    if (blocked) {
      expect(driver.take()).toEqual([]);
      driver.queuedBytes = 0;
      driver.resumeWrites();
      scheduler.drainDeferred();
    }

    await owner.transport.drain();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([
      { kind: FrameKind.Refuse, reason, id: open.id },
      { kind: FrameKind.Listen }
    ]);
    expect(service.connection).toBeUndefined();
    owner.dispose();
  });

  it('should_announce_the_next_phase_once_after_an_early_open_and_close', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const calculator = new CalculatorChannel(owner.transport, NO_CHECKS);
    const listening = vi.fn();

    calculator.subscribeOpen(listening);
    driver.handleOpen = (receiver) => {
      receiver.receive(createCalculatorOpenBatch(7));
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    };

    owner.start();
    scheduler.drainDeferred();
    await owner.transport.drain();
    expect(listening).toHaveBeenCalledOnce();
    expect(driver.take().flatMap(({ frames }) => frames.map(({ kind }) => kind))).toEqual([
      FrameKind.Ack,
      FrameKind.Listen
    ]);
    owner.dispose();
  });

  it.each([false, true])('should_keep_a_blocked_listen_unless_an_attempt_supersedes_it (%s)', async (accept) => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const calculator = new CalculatorChannel(owner.transport, NO_CHECKS);
    const request = open(7);

    if (request.kind !== FrameKind.Open) throw new Error('Expected Open');
    driver.queuedBytes = 16 * 1024 * 1024;
    owner.start();
    scheduler.drainDeferred();
    driver.deliver(Role.Provider, NO_CONNECTION, { ...request, fingerprint: request.fingerprint + 1 });
    if (accept) driver.dispatch(createCalculatorOpenBatch(8));
    driver.queuedBytes = 0;
    driver.resumeWrites();
    scheduler.drainDeferred();
    await owner.transport.drain();
    expect(driver.take().flatMap(({ frames }) => frames)).toMatchObject([
      { kind: FrameKind.Refuse, id: 7 },
      accept ? { kind: FrameKind.Ack, id: 8 } : { kind: FrameKind.Listen }
    ]);
    expect(calculator.connection).toBe(accept ? CONNECTION : undefined);
    owner.dispose();
  });

  it('should_register_both_routes_before_the_first_read_and_start_each_once', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const calculator = new CalculatorChannel(owner.transport, NO_CHECKS);
    const user = new UserChannel(owner.transport, HEALTH_CHECK);
    const active = vi.fn();
    const init = vi.fn();

    calculator.subscribeAck(active);
    user.subscribeOpen(init);
    driver.handleOpen = (receiver) => {
      expect(() => owner.start()).toThrow(TypeError);
      receiver.receive(createCalculatorOpenBatch(7));
      driver.deliver(Role.Client, NO_CONNECTION, { kind: FrameKind.Listen });
    };

    user.runHealthCheck();
    scheduler.drainDeferred();
    expect(scheduler.timerCount).toBe(0);
    expect(driver.openCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
    owner.start();
    scheduler.drainDeferred();
    await owner.transport.drain();
    expect(driver.openCount).toBe(1);
    expect(active).toHaveBeenCalledOnce();
    expect(init).toHaveBeenCalledOnce();
    expect(driver.take().flatMap(({ frames }) => frames.map(({ kind }) => kind))).toEqual([
      FrameKind.Ack,
      FrameKind.Open
    ]);
    expect(() => owner.start()).toThrow(TypeError);
    owner.dispose();
    expect(scheduler.timerCount).toBe(0);
    expect(driver.closeCount).toBe(1);
  });

  it('should_release_a_prepared_driver_without_io_when_setup_is_cancelled', async () => {
    const driver = Object.assign(new IdleDriver(), { dispose: vi.fn() });
    const pause = vi.spyOn(driver, 'pause');
    const resume = vi.spyOn(driver, 'resume');
    const owner = Transport.prepare(driver);
    const user = new UserChannel(owner.transport, HEALTH_CHECK);

    owner.transport.pauseReading();
    expect(() => Transport.prepare(driver)).toThrow(TypeError);
    expect(() => new UserChannel(owner.transport, NO_CHECKS)).toThrow(TypeError);
    owner.dispose();
    owner.dispose();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(() => owner.start()).toThrow(TypeError);
    expect(driver.openCount).toBe(0);
    expect(driver.idleStates).toEqual([]);
    expect(pause).not.toHaveBeenCalled();
    expect(resume).not.toHaveBeenCalled();
    expect(driver.postedBatches).toEqual([]);
    expect(driver.dispose).toHaveBeenCalledOnce();
    Transport.prepare(driver).dispose();
    expect(driver.dispose).toHaveBeenCalledTimes(2);
  });

  it('should_close_all_prepared_endpoints_on_synchronous_disconnect', async () => {
    const driver = Object.assign(new ReentrantDriver(), { dispose: vi.fn() });
    const owner = Transport.prepare(driver);
    const user = new UserChannel(owner.transport, HEALTH_CHECK);
    const calculator = new CalculatorChannel(owner.transport, HEALTH_CHECK);

    driver.handleOpen = (receiver) => receiver.handleDisconnect(ErrorCode.Overload);
    owner.start();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.Overload);
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.Overload);
    expect(driver.subscriptionCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
    expect(driver.dispose).toHaveBeenCalledOnce();
    expect(() => owner.start()).toThrow(TypeError);
  });

  it('should_revoke_previous_attachments_when_start_fails_partway_through_activation', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const user = new UserChannel(owner.transport, HEALTH_CHECK);
    const calculator = new CalculatorChannel(owner.transport, HEALTH_CHECK);
    const failure = new Error('second activation');

    vi.spyOn(scheduler, 'defer')
      .mockImplementationOnce((task) => scheduler.deferredTasks.push(task))
      .mockImplementationOnce(() => {
        throw failure;
      });
    expect(() => owner.start()).toThrow(failure);
    scheduler.drainDeferred();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    expect(scheduler.timerCount).toBe(0);
    expect(driver.subscriptionCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
  });

  it('should_wait_for_deferred_startup_and_the_corresponding_write_receipt', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });

    new UserChannel(owner.transport, NO_CHECKS);
    vi.spyOn(driver, 'submit').mockReturnValue(Submission.PENDING);

    const drained = vi.fn();
    const wait = owner.transport.drain().then(drained);

    owner.start();
    await settle();
    expect(drained).not.toHaveBeenCalled();
    scheduler.drainDeferred();
    expect(driver.submit).toHaveBeenCalledOnce();
    driver.resumeWrites();
    await settle();
    expect(drained).not.toHaveBeenCalled();
    driver.completeWrite(1);
    await wait;
    expect(drained).toHaveBeenCalledOnce();
    owner.dispose();
  });

  it('should_reject_a_role_added_to_the_driver_after_preparation', () => {
    const driver = new ReentrantDriver();

    Object.defineProperty(driver, 'capabilities', { value: Capabilities.CLIENT, configurable: true });

    const owner = Transport.prepare(driver);

    Object.defineProperty(driver, 'capabilities', { value: Capabilities.ALL });
    expect(owner.transport.driver.capabilities).toBe(Capabilities.CLIENT);
    expect(Object.isFrozen(owner.transport.driver)).toBe(true);
    expect(owner.transport.driver).not.toHaveProperty('submit');
    expect(() => new CalculatorChannel(owner.transport, NO_CHECKS)).toThrow(TypeError);
    expect(() => Relay.attach(owner.transport, CHANNEL, Role.Provider)).toThrow(TypeError);
    expect(() => new UserChannel(owner.transport, NO_CHECKS)).toThrow(TypeError);
    expect(driver.openCount).toBe(0);
    owner.dispose();
  });
});
