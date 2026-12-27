import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { SampleState, collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { RuntimeScheduler } from '@typeport/duplex-transport';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as login from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  ack,
  CHANNEL,
  CONNECTION,
  createBatch,
  HEALTH_CHECK,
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
import { takeFrameKinds } from '../../support/channel/frames.js';
import { SynchronousIntervalScheduler } from '../../support/connection/scheduler.js';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { createCalculatorOpenBatch } from '../../support/role-tests.js';
import { IdleDriver, ReentrantDriver } from '../../support/startup.js';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('a channel whose startup fails', () => {
  it('should end the session of an early open when defer throws', async () => {
    const driver = new ReentrantDriver();
    const scheduler = new RuntimeScheduler();
    const transport = startTransport(driver, { scheduler, metrics: collectTransportMetrics });
    const failure = new Error('defer failed');

    driver.handleOpen = (receiver) => {
      receiver.receive(createCalculatorOpenBatch(7));
      vi.spyOn(scheduler, 'defer').mockImplementationOnce(() => {
        throw failure;
      });
    };

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow(failure);
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Ack, FrameKind.Close]);
    expect(getTransportMetrics(transport)!.read().attachedChannels).toBe(0);
    expect(driver.subscriptionCount).toBe(0);

    driver.handleOpen = undefined;

    const recovered = new provider.CalculatorChannel(transport, NO_CHECKS);

    await settle();
    expect(recovered.connection).toBeUndefined();
    expect(driver.subscriptionCount).toBe(1);
    driver.dispatch(createCalculatorOpenBatch(8));
    expect(recovered.connection).toBeDefined();
    recovered.close();
  });

  it('should end the session of an early open when every defer throws', () => {
    const scheduler = new RuntimeScheduler();
    const driver = new ReentrantDriver();
    const transport = startTransport(driver, { scheduler, metrics: collectTransportMetrics });
    const failure = new Error('defer failed');
    const { emit } = captureReportedErrors(failure);

    vi.spyOn(scheduler, 'defer').mockImplementation(() => {
      throw failure;
    });
    driver.handleOpen = (receiver) => receiver.receive(createCalculatorOpenBatch(7));

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow(failure);
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Ack, FrameKind.Close]);
    expect(getTransportMetrics(transport)!.read().attachedChannels).toBe(0);
    expect(driver.subscriptionCount).toBe(0);
  });

  it('should end the session of an early open when the driver fails to become active', () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    driver.handleIdle = (idle) => {
      if (idle) return;
      driver.dispatch(createCalculatorOpenBatch(7));
      throw new Error('idle failed');
    };

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow('idle failed');
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Ack, FrameKind.Close]);
    expect(getTransportMetrics(transport)!.read().attachedChannels).toBe(0);
    expect(driver.idleStates).toEqual([true, false, true]);
    expect(driver.subscriptionCount).toBe(1);
  });

  it('should finish an early session close after capacity returns when startup fails', async () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const metrics = getTransportMetrics(transport)!;
    const failure = new Error('idle failed');

    driver.handleIdle = (idle) => {
      if (idle) return;
      driver.dispatch(createCalculatorOpenBatch(7));
      driver.queuedBytes = MAX_BUFFERED_BYTES;
      throw failure;
    };

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow(failure);
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Ack]);
    expect(metrics.read()).toMatchObject({ attachedChannels: 1, waitingForCapacity: true });
    driver.handleIdle = undefined;
    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow('already has a Provider');
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await transport.drain();
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Close]);
    expect(metrics.read()).toMatchObject({ attachedChannels: 0, waitingForCapacity: false });

    const replacement = new provider.CalculatorChannel(transport, NO_CHECKS);

    await settle();
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Listen]);
    replacement.close();
  });

  it('should end the transport when driver open throws after an early open', () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    driver.handleOpen = (receiver) => {
      receiver.receive(createCalculatorOpenBatch(7));
      throw new Error('open failed');
    };

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow('open failed');
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read().state).toBe(SampleState.End);
    driver.handleOpen = undefined;
    expect(startTransport(driver).endReason).toBeUndefined();
  });

  it('should close the channel when the interval fails to start', async () => {
    const scheduler = new RuntimeScheduler();
    const driver = new MemoryDriver();
    const failure = new Error('interval failed');
    let start!: () => void;

    vi.spyOn(scheduler, 'defer').mockImplementationOnce((task) => (start = task));
    vi.spyOn(scheduler, 'scheduleInterval').mockImplementation(() => {
      throw failure;
    });

    const user = new client.UserChannel(startTransport(driver, { scheduler }), HEALTH_CHECK);

    expect(start).toThrow(failure);
    await expect(user.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(driver.isOpen).toBe(false);
  });
});

describe('an endpoint attached while the subscription changes', () => {
  it('should keep a nested sibling subscribed after the first channel closes', async () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver);
    let sibling!: provider.CalculatorChannel;

    driver.handleOpen = (receiver) => {
      receiver.receive(encode(createBatch(Role.Provider, NO_CONNECTION, ack())));
      receiver.receive(
        encode(createBatch(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel }))
      );
      sibling = new provider.CalculatorChannel(transport, NO_CHECKS);
    };

    const user = new client.UserChannel(transport, NO_CHECKS);

    expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
    await settle();
    expect(driver.openCount).toBe(1);
    expect(driver.subscriptionCount).toBe(1);
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    expect(sibling.connection).toBeDefined();
    sibling.close();
  });

  it('should close a nested sibling when driver open throws', async () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver);
    let sibling!: login.ServiceChannel;

    driver.handleOpen = () => {
      sibling = new login.ServiceChannel(transport, NO_CHECKS);
      throw new Error('open failed');
    };

    expect(() => new provider.CalculatorChannel(transport, NO_CHECKS)).toThrow('open failed');
    await expect(sibling.closeEvent).resolves.toBe(ErrorCode.ConnectionLoss);
    expect(() => startTransport(driver)).not.toThrow();
  });

  it('should subscribe again for a sibling attached while the subscription closes', async () => {
    const driver = new ReentrantDriver();
    const transport = startTransport(driver);
    const calculator = new provider.CalculatorChannel(transport, NO_CHECKS);
    let sibling: provider.CalculatorChannel | undefined;

    await settle();
    driver.handleClose = () => {
      sibling ??= new provider.CalculatorChannel(transport, NO_CHECKS);
    };

    calculator.close();
    await settle();
    expect(driver.openCount).toBe(2);
    expect(driver.subscriptionCount).toBe(1);
    driver.deliver(Role.Provider, NO_CONNECTION, open());
    expect(sibling!.connection).toBeDefined();
    sibling!.close();
  });

  it('should leave the driver idle when the channel closes while the driver becomes active', () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver);

    driver.handleIdle = (idle) => {
      if (idle) return;
      driver.deliver(Role.Client, NO_CONNECTION, ack());
      driver.deliver(Role.Client, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });
    };

    const user = new client.UserChannel(transport, NO_CHECKS);

    expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
    expect(driver.idleStates.at(-1)).toBe(true);
  });
});

describe('a relay whose startup fails', () => {
  it('should close the connection and resume reading', () => {
    const driver = new IdleDriver();
    const transport = startTransport(driver, { metrics: collectTransportMetrics });
    const resume = vi.spyOn(driver, 'resume');

    driver.handleIdle = (idle) => {
      if (idle) return;
      driver.deliver(Role.Provider, CONNECTION, logFrame('early'));
      throw new Error('idle failed');
    };

    expect(() => Relay.attach(transport, CHANNEL, Role.Provider)).toThrow('idle failed');
    transport.closeAll(ErrorCode.ClosedChannel);

    const metrics = getTransportMetrics(transport)!.read();

    expect(metrics.readPauses).toBe(1);
    expect(metrics.readPauseActive).toBe(false);
    expect(metrics.attachedChannels).toBe(0);
    expect(resume).toHaveBeenCalledOnce();
    expect(takeFrameKinds(driver)).toEqual([FrameKind.Close]);
  });
});

describe('a scheduler that runs an interval synchronously', () => {
  it('should cancel the interval once when its first task closes the channel', async () => {
    const scheduler = new SynchronousIntervalScheduler();
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver, { scheduler }), HEALTH_CHECK);

    scheduler.handleInterval = () => user.close();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    await waitForSettlement();
    user.close();
    driver.disconnect();
    expect(scheduler.cancel).toHaveBeenCalledOnce();
    expect(driver.isOpen).toBe(false);
  });

  it('should leave no timer running when the channel closes before the interval returns', async () => {
    vi.useFakeTimers();

    const scheduler = new RuntimeScheduler();
    const user = new client.UserChannel(startTransport(new MemoryDriver(), { scheduler }), HEALTH_CHECK);
    const scheduleInterval = scheduler.scheduleInterval.bind(scheduler);

    vi.spyOn(scheduler, 'scheduleInterval').mockImplementation((period, task) => {
      const cancel = scheduleInterval(period, task);

      user.close();

      return cancel;
    });
    await settle();
    await expect(user.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('should cancel the interval once when the channel closes later', async () => {
    const scheduler = new SynchronousIntervalScheduler();
    const driver = new MemoryDriver();
    const user = new client.UserChannel(startTransport(driver, { scheduler }), HEALTH_CHECK);

    await settle();
    expect(scheduler.cancel).not.toHaveBeenCalled();
    user.close();
    driver.disconnect();
    expect(scheduler.cancel).toHaveBeenCalledOnce();
  });
});
