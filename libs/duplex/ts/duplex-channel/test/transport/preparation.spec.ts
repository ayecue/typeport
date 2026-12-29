import { Relay } from '@typeport/duplex-relay';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Capabilities, ErrorCode, Role } from '@typeport/duplex-core';
import { Submission, Transport } from '@typeport/duplex-transport';
import { UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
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
} from '@typeport/duplex-test-support/harness/channel';
import { Login, ServiceChannel } from '@typeport/duplex-test-support/fixtures/login.provider';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { LoginProvider } from '../support/login-provider.js';
import { createCalculatorOpenBatch } from '../support/role-tests.js';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { IdleDriver, ReentrantDriver } from '../support/startup.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('prepared transports', () => {
  it.each([
    { reason: ErrorCode.VersionMismatch, blocked: false },
    { reason: ErrorCode.MalformedMessage, blocked: false },
    { reason: ErrorCode.VersionMismatch, blocked: true },
    { reason: ErrorCode.MalformedMessage, blocked: true }
  ])('should listen after an early refusal ($reason, blocked: $blocked)', async ({ reason, blocked }) => {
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

  it('should announce the next phase once after an early open and close', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const calculator = new CalculatorChannel(owner.transport, NO_CHECKS);
    const listening = vi.fn();

    calculator.subscribeHandshake(listening);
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

  it.each([false, true])('should keep a blocked listen unless an attempt supersedes it (%s)', async (accept) => {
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

  it('should register both routes before the first read and start each once', async () => {
    const scheduler = new TurnScheduler();
    const driver = new ReentrantDriver();
    const owner = Transport.prepare(driver, { scheduler });
    const calculator = new CalculatorChannel(owner.transport, NO_CHECKS);
    const user = new UserChannel(owner.transport, HEALTH_CHECK);
    const active = vi.fn();
    const init = vi.fn();

    calculator.subscribeAck(active);
    user.subscribeHandshake(init);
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

  it('should release a prepared driver without io when setup is cancelled', async () => {
    const driver = Object.assign(new IdleDriver(), { dispose: vi.fn() });
    const pause = vi.spyOn(driver, 'pause');
    const resume = vi.spyOn(driver, 'resume');
    const owner = Transport.prepare(driver);
    const user = new UserChannel(owner.transport, HEALTH_CHECK);

    owner.transport.pause();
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

  it('should close all prepared endpoints on synchronous disconnect', async () => {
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

  it('should revoke previous attachments when start fails partway through activation', async () => {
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

  it('should wait for deferred startup and the corresponding write receipt', async () => {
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

  it('should reject a role added to the driver after preparation', () => {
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
