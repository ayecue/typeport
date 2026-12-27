import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';
import { Deadline } from '@typeport/duplex-transport/endpoint';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { DeadlineTimer } from '../../src/dispatch/deadlines.js';
import { IncomingFlowTable } from '../../src/flows/inbound/table.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CHANNEL,
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { SchedulerOperation, FailingScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { createClient, createMember, MEMBER_CHANNEL } from '../support/transport/scheduling-failure.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('a flush whose scheduling fails', () => {
  it('should flush a single committed write after the scheduler throws', async () => {
    const { driver, scheduler, user } = createClient();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    user.send(new client.Log({ text: 'only' }));
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(driver.take()).toHaveLength(0);
    await Promise.resolve();
    expect(driver.take()).toHaveLength(1);
    user.close();
    driver.disconnect();
  });

  it('should send the waiting output in order with the next write', () => {
    const { driver, scheduler, user } = createClient();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    user.send(new client.Log({ text: 'first' }));
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(scheduler.deferredTasks).toHaveLength(0);
    user.send(new client.Log({ text: 'second' }));
    expect(scheduler.deferredTasks).toHaveLength(1);
    scheduler.drainDeferred();

    const batches = driver.take();

    expect(batches).toHaveLength(1);
    expect(batches[0]!.frames).toMatchObject([
      { body: encodeBody(new client.Log({ text: 'first' })) },
      { body: encodeBody(new client.Log({ text: 'second' })) }
    ]);
    user.close();
    driver.disconnect();
  });

  it('should flush a committed write after a cleared stream callback runs', async () => {
    const driver = new MemoryDriver();
    const streamFlushes: (() => void)[] = [];

    driver.deferStreamFlush = (flush) => streamFlushes.push(flush);

    const { scheduler, user } = createClient(driver);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const { stream, response } = user.send(new client.Sum());

    void response.catch(() => undefined);
    void stream.send(1n);
    scheduler.drainDeferred();
    expect(streamFlushes).toHaveLength(1);
    driver.resumeWrites();
    expect(driver.take()).toHaveLength(1);

    scheduler.failsNext = SchedulerOperation.Defer;
    user.send(new client.Log({ text: 'later' }));
    expect(reportedErrors).toEqual([scheduler.failure]);
    streamFlushes.shift()!();
    expect(driver.take()).toHaveLength(0);
    await Promise.resolve();
    expect(driver.take()).toMatchObject([{ frames: [{ body: encodeBody(new client.Log({ text: 'later' })) }] }]);
    user.close();
    driver.disconnect();
  });

  it('should flush at once when the driver fails to defer a stream flush', () => {
    const driver = new MemoryDriver();
    const streamFlushes: (() => void)[] = [];
    const failure = new Error('stream flush failed');
    const { reportedErrors } = captureReportedErrors(failure);
    let shouldFail = true;

    driver.deferStreamFlush = (flush) => {
      streamFlushes.push(flush);
      if (!shouldFail) return;
      shouldFail = false;
      throw failure;
    };

    const { scheduler, user } = createClient(driver);
    const startSum = (): void => {
      const { stream, response } = user.send(new client.Sum());

      void response.catch(() => undefined);
      void stream.send(1n);
      scheduler.drainDeferred();
    };

    startSum();
    expect(reportedErrors).toEqual([failure]);
    expect(driver.take()).toHaveLength(1);
    streamFlushes.shift()!();
    expect(driver.take()).toHaveLength(0);
    startSum();
    expect(streamFlushes).toHaveLength(1);
    streamFlushes[0]!();
    expect(driver.take()).toHaveLength(1);
    user.close();
    driver.disconnect();
  });
});

describe('request deadlines', () => {
  it('should keep an earlier deadline scheduled while reading the clock', () => {
    const scheduler = new FailingScheduler();
    const flows = new IncomingFlowTable(1);
    const timer = new DeadlineTimer(scheduler, flows);
    const passes = vi.spyOn(flows, 'listFlows');

    vi.spyOn(scheduler, 'getTime').mockImplementationOnce(() => {
      timer.scheduleDeadline(50);

      return scheduler.now;
    });
    timer.scheduleDeadline(100);
    scheduler.advanceTime(49);
    expect(passes).not.toHaveBeenCalled();
    scheduler.advanceTime(1);
    expect(passes).toHaveBeenCalledOnce();
    expect(scheduler.timerCount).toBe(0);
  });
});

describe.each(['request', 'delivery'])('%s deadlines', (kind) => {
  function createTimer(scheduler: FailingScheduler, onDeadline: () => void) {
    if (kind === 'request') {
      const flows = new IncomingFlowTable(1);
      const timer = new DeadlineTimer(scheduler, flows);

      vi.spyOn(flows, 'listFlows').mockImplementation(() => {
        onDeadline();

        return [];
      });

      return (at: number) => timer.scheduleDeadline(at);
    }

    const clock = new Deadline(scheduler, onDeadline);

    return (at: number) => clock.schedule(at, at - scheduler.now);
  }

  it('should schedule the same deadline after a failed registration', () => {
    const scheduler = new FailingScheduler();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const onDeadline = vi.fn();
    const schedule = createTimer(scheduler, onDeadline);

    scheduler.prepareFailure = (task) => scheduler.deferredTasks.push(task);
    scheduler.failsNext = SchedulerOperation.Timeout;
    schedule(5);
    expect(reportedErrors).toEqual([scheduler.failure]);
    schedule(5);
    scheduler.drainDeferred();
    expect(onDeadline).not.toHaveBeenCalled();
    expect(scheduler.timerCount).toBe(1);
    scheduler.advanceTime(5);
    expect(onDeadline).toHaveBeenCalledOnce();
  });

  it('should preserve the replacement deadline when an inline callback throws', () => {
    const { reportedErrors } = captureReportedErrors();
    const scheduler = new FailingScheduler();
    const failure = new Error('deadline handler failed');
    let runs = 0;
    const schedule = createTimer(scheduler, () => {
      if (++runs > 1) return;
      schedule(5);
      throw failure;
    });

    scheduler.failsNext = SchedulerOperation.Timeout;
    scheduler.prepareFailure = (task) => task();
    expect(() => schedule(0)).toThrow(failure);
    expect(reportedErrors).toEqual([]);
    schedule(5);
    expect(scheduler.timerCount).toBe(1);
    scheduler.advanceTime(5);
    expect(runs).toBe(2);
  });
});

describe('a capacity request whose scheduling fails', () => {
  it('should schedule the retry again with the next request', () => {
    const { driver, scheduler, transport, user } = createClient();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    scheduler.failsNext = SchedulerOperation.Timeout;

    const first = createMember(transport);

    scheduler.drainDeferred();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(scheduler.timerCount).toBe(0);
    user.close();
    expect(scheduler.timerCount).toBe(1);
    driver.queuedBytes = 0;
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    expect(driver.take().map(({ channel }) => channel)).toEqual([CHANNEL, MEMBER_CHANNEL]);
    first.close();
    driver.disconnect();
  });

  it('should resume the siblings of an endpoint whose flush is not scheduled', () => {
    const driver = new MemoryDriver();
    const scheduler = new FailingScheduler();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const transport = startTransport(driver, { scheduler });
    const user = new client.UserChannel(transport, NO_CHECKS);
    const sibling = createMember(transport);

    driver.queuedBytes = MAX_BUFFERED_BYTES;
    scheduler.drainDeferred();
    expect(driver.take()).toHaveLength(0);
    driver.queuedBytes = 0;
    scheduler.failsNext = SchedulerOperation.Defer;
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(driver.take().map(({ channel }) => channel)).toEqual([CHANNEL, MEMBER_CHANNEL]);
    user.close();
    sibling.close();
    driver.disconnect();
  });
});
