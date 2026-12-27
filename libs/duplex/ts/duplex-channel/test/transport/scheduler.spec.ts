import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { Role } from '@typeport/duplex-core';
import { RuntimeScheduler } from '@typeport/duplex-transport';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CONNECTION,
  HEALTH_CHECK,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createNotificationSequence } from '../support/order.js';
import { DeferredScheduler, TaskScheduler, TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('Scheduler extraction', () => {
  it('should distinguish deferred continuation from next turn task on runtime scheduler', async () => {
    const scheduler = new RuntimeScheduler();
    const order: string[] = [];

    await new Promise<void>((resolve) => {
      scheduler.scheduleNextTurn(() => {
        order.push('next-turn');
        resolve();
      });
      scheduler.defer(() => order.push('microtask'));
    });

    expect(order).toEqual(['microtask', 'next-turn']);
  });

  it('should release message channel ports and fallback when globals are absent', async () => {
    const scheduler = new RuntimeScheduler();
    const closed: string[] = [];
    const OriginalMessageChannel = globalThis.MessageChannel;

    class SpyMessageChannel {
      readonly port1: MessagePort;
      readonly port2: MessagePort;

      constructor() {
        const channel = new OriginalMessageChannel();
        const close1 = channel.port1.close.bind(channel.port1);
        const close2 = channel.port2.close.bind(channel.port2);

        channel.port1.close = () => {
          closed.push('port1');
          close1();
        };

        channel.port2.close = () => {
          closed.push('port2');
          close2();
        };

        this.port1 = channel.port1;
        this.port2 = channel.port2;
      }
    }

    vi.stubGlobal('setImmediate', undefined);
    vi.stubGlobal('MessageChannel', SpyMessageChannel);
    try {
      await new Promise<void>((resolve) => scheduler.scheduleNextTurn(resolve));
      expect(closed).toEqual(['port1', 'port2']);

      vi.stubGlobal('MessageChannel', undefined);
      await new Promise<void>((resolve) => scheduler.scheduleNextTurn(resolve));
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it('should use injected test schedulers for continuations timers and clock', async () => {
    const driver = new MemoryDriver();
    const scheduler = new DeferredScheduler();
    const interval = vi.spyOn(scheduler, 'scheduleInterval');
    const transport = startTransport(driver, { scheduler });
    const user = new client.UserChannel(transport, HEALTH_CHECK);

    expect(driver.postedBatches).toHaveLength(0);
    expect(scheduler.deferredTasks).toHaveLength(1);
    scheduler.drainDeferred();
    expect(interval).toHaveBeenCalledWith(HEALTH_CHECK.healthCheck.interval, expect.any(Function));
    expect(driver.postedBatches).toHaveLength(1);
    user.close();
    driver.disconnect();

    const turnScheduler = new TurnScheduler();

    turnScheduler.now = 42;
    expect(turnScheduler.getTime()).toBe(42);

    const taskScheduler = new TaskScheduler();
    const ran: string[] = [];

    await new Promise<void>((resolve) => {
      taskScheduler.defer(() => {
        ran.push('task');
        resolve();
      });
      queueMicrotask(() => ran.push('microtask'));
    });
    expect(ran).toEqual(['microtask', 'task']);
  });

  it('should preserve driver stream flush capability alongside custom scheduler', () => {
    const driver = new MemoryDriver();
    const streamFlushes: (() => void)[] = [];

    driver.deferStreamFlush = (flush) => {
      streamFlushes.push(flush);
    };

    const scheduler = new DeferredScheduler();
    const transport = startTransport(driver, { scheduler });
    const user = new client.UserChannel(transport, NO_CHECKS);

    scheduler.drainDeferred();
    driver.deliver(0, NO_CONNECTION, ack());
    scheduler.drainDeferred();
    driver.take();

    const { stream, response } = user.send(new client.Sum());

    void response.catch(() => undefined);
    void stream.send(1n);
    scheduler.drainDeferred();
    expect(streamFlushes).toHaveLength(1);
    expect(driver.postedBatches).toHaveLength(0);
    streamFlushes.shift()!();
    expect(driver.postedBatches).toHaveLength(1);
    user.close();
    driver.disconnect();
  });

  it('should separate continuations after turn flushes next turn cycles and manual timers', () => {
    const setTimeoutSpy = vi.spyOn(globalThis, 'setTimeout');
    const setIntervalSpy = vi.spyOn(globalThis, 'setInterval');
    const driver = new MemoryDriver();
    const streamFlushes: (() => void)[] = [];

    driver.deferStreamFlush = (flush) => {
      streamFlushes.push(flush);
    };

    const scheduler = new TurnScheduler();
    const transport = startTransport(driver, { scheduler });
    const user = new client.UserChannel(transport, HEALTH_CHECK);
    const handled: number[] = [];

    user.use(
      new (class extends client.UserRouter {
        override handleProgress(): void {
          handled.push(scheduler.now);
          scheduler.now += 2;
        }
      })()
    );

    expect(scheduler.deferredTasks).toHaveLength(1);
    expect(scheduler.nextTurnTasks).toHaveLength(0);
    expect(streamFlushes).toHaveLength(0);
    scheduler.drainDeferred();
    expect(driver.take()).toHaveLength(1);
    expect(scheduler.timerCount).toBe(1);
    expect(setTimeoutSpy).not.toHaveBeenCalled();
    expect(setIntervalSpy).not.toHaveBeenCalled();

    driver.deliver(Role.Client, NO_CONNECTION, ack());
    scheduler.drainDeferred();
    driver.take();

    const { stream, response } = user.send(new client.Sum());

    void response.catch(() => undefined);
    void stream.send(1n);
    expect(streamFlushes).toHaveLength(0);
    expect(scheduler.deferredTasks.length).toBeGreaterThan(0);
    scheduler.drainDeferred();
    expect(streamFlushes).toHaveLength(1);
    expect(scheduler.nextTurnTasks).toHaveLength(0);
    expect(driver.postedBatches).toHaveLength(0);
    streamFlushes.shift()!();
    expect(driver.take()).toHaveLength(1);

    driver.deliver(Role.Client, CONNECTION, ...createNotificationSequence(3));
    expect(handled).toHaveLength(1);
    expect(scheduler.nextTurnTasks).toHaveLength(1);
    expect(scheduler.deferredTasks).toHaveLength(0);
    expect(streamFlushes).toHaveLength(0);

    while (scheduler.nextTurnTasks.length > 0) scheduler.runCycle();
    expect(handled).toHaveLength(3);

    // First health-check tick clears recent activity; second tick sends Ping.
    scheduler.advanceTime(HEALTH_CHECK.healthCheck.interval);
    scheduler.drainDeferred();
    expect(driver.take()).toHaveLength(0);
    scheduler.advanceTime(HEALTH_CHECK.healthCheck.interval);
    scheduler.drainDeferred();
    expect(driver.take()).toHaveLength(1);
    expect(setTimeoutSpy).not.toHaveBeenCalled();
    expect(setIntervalSpy).not.toHaveBeenCalled();

    user.close();
    expect(scheduler.timerCount).toBe(0);
    driver.disconnect();
  });
});
