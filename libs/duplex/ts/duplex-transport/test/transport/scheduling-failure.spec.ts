import { describe, expect, it, vi } from 'vitest';

import { WorkQueue } from '../../src/dispatch/queue.js';
import { Hub } from '../../src/hub/runtime.js';
import { FlushSchedule } from '../../src/output/flush.js';
import { MemoryDriver } from '../support/drivers.js';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { SchedulerOperation, FailingScheduler, TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { CycleReads, enqueue, runAll } from '../support/work-queue.js';

describe('a flush whose scheduling fails', () => {
  const createFlushSchedule = (flush: () => void) => {
    const scheduler = new FailingScheduler();
    const schedule: FlushSchedule = new FlushSchedule(new MemoryDriver(), scheduler, Hub.current, () => {
      schedule.clear();
      flush();
    });

    return { scheduler, schedule };
  };

  it('should flush at once when another settle round is not scheduled', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    schedule.recordWrite(false);
    schedule.recordWrite(false);
    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.drainDeferred();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(flushCount).toBe(1);
    schedule.recordWrite(false);
    scheduler.drainDeferred();
    expect(flushCount).toBe(2);
  });

  it('should keep the flush scheduled inside a task that ran inline', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => {
      if (++flushCount > 1) return;
      schedule.schedule();
    });

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => task();
    expect(() => schedule.schedule()).toThrow(scheduler.failure);
    expect(scheduler.deferredTasks).toHaveLength(1);
    schedule.schedule();
    expect(scheduler.deferredTasks).toHaveLength(1);
    scheduler.drainDeferred();
    expect(flushCount).toBe(2);
  });

  it('should throw the error of a task that ran inline', () => {
    const { reportedErrors } = captureReportedErrors();
    const failure = new Error('flush failed');
    const { scheduler, schedule } = createFlushSchedule(() => {
      throw failure;
    });

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => task();
    expect(() => schedule.schedule()).toThrow(failure);
    expect(reportedErrors).toEqual([]);
  });

  it('should flush once when the scheduler accepts the task before failing', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => scheduler.deferredTasks.push(task);
    schedule.schedule();
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure]);
    scheduler.drainDeferred();
    expect(flushCount).toBe(1);
  });

  it('should flush once when scheduling fails twice', async () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    schedule.schedule();
    scheduler.failsNext = SchedulerOperation.Defer;
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure, scheduler.failure]);
    expect(flushCount).toBe(0);
    await Promise.resolve();
    expect(flushCount).toBe(1);
  });

  it('should leave the flush to a later schedule that succeeds', async () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    schedule.schedule();
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure]);
    await Promise.resolve();
    expect(flushCount).toBe(0);
    scheduler.drainDeferred();
    expect(flushCount).toBe(1);
  });

  it('should not flush after the schedule is cleared', async () => {
    const flush = vi.fn();
    const { scheduler, schedule } = createFlushSchedule(flush);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = SchedulerOperation.Defer;
    schedule.schedule();
    schedule.clear();
    expect(reportedErrors).toEqual([scheduler.failure]);
    await Promise.resolve();
    expect(flush).not.toHaveBeenCalled();
  });
});

describe('a dispatch cycle whose scheduling fails', () => {
  const createQueue = () => {
    const scheduler = new FailingScheduler();

    return { scheduler, queue: new WorkQueue(scheduler, Hub.current, new CycleReads()) };
  };

  it('should process the waiting work with the next work', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const handled: string[] = [];

    scheduler.failsNext = SchedulerOperation.Defer;
    queue.enqueue({ proceed: () => handled.push('first') });
    expect(reportedErrors).toEqual([scheduler.failure]);
    queue.enqueue({ proceed: () => handled.push('second') });
    runAll(scheduler);
    expect(handled).toEqual(['first', 'second']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should process the work of a sibling with the scheduler of the sibling', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const siblingScheduler = new TurnScheduler();
    const sibling = new WorkQueue(siblingScheduler, Hub.current, new CycleReads());
    const handled: string[] = [];

    Hub.current.beginEvent();
    queue.enqueue({ proceed: () => handled.push('first') });
    queue.enqueue({ proceed: () => handled.push('second') });
    sibling.enqueue({ proceed: () => handled.push('sibling') });
    scheduler.failsNext = SchedulerOperation.Defer;
    Hub.current.endEvent();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(scheduler.deferredTasks).toHaveLength(0);
    expect(siblingScheduler.deferredTasks).toHaveLength(1);
    runAll(siblingScheduler);
    expect(handled).toEqual(['first', 'second', 'sibling']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should finish the event and continue when the next turn is not scheduled', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const handled: string[] = [];

    queue.enqueue({
      proceed: () => {
        handled.push('first');
        scheduler.now += 2;
      }
    });
    queue.enqueue({ proceed: () => handled.push('second') });

    const siblingScheduler = new TurnScheduler();
    const sibling = new WorkQueue(siblingScheduler, Hub.current, new CycleReads());

    sibling.enqueue({ proceed: () => handled.push('sibling') });
    // The sibling is at the front once the first transport used up the time of the cycle.
    vi.spyOn(siblingScheduler, 'scheduleNextTurn').mockImplementationOnce(() => {
      throw scheduler.failure;
    });
    runAll(scheduler, siblingScheduler);
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(Hub.current.inEvent).toBe(false);
    expect([...handled].sort()).toEqual(['first', 'second', 'sibling']);
    expect(handled.indexOf('first')).toBeLessThan(handled.indexOf('second'));
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should preserve the error of a receiver', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const failure = new Error('receive failed');
    const receive = (): void => {
      Hub.current.beginEvent();
      try {
        queue.enqueue({ proceed() {} });
        throw failure;
      } finally {
        Hub.current.endEvent();
      }
    };

    scheduler.failsNext = SchedulerOperation.Defer;
    expect(receive).toThrow(failure);
    expect(reportedErrors).toEqual([scheduler.failure]);
    Hub.current.processAfterBatch(queue);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should throw the error of a cycle that ran inline', () => {
    const { reportedErrors } = captureReportedErrors();
    const { scheduler, queue } = createQueue();
    const failure = new Error('work failed');

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => task();
    expect(() =>
      queue.enqueue({
        proceed() {
          throw failure;
        }
      })
    ).toThrow(failure);
    expect(reportedErrors).toEqual([]);
    expect(Hub.current.queuedCount).toBe(0);
    expect(queue.hasMore).toBe(false);

    const proceed = vi.fn();

    queue.enqueue({ proceed });
    runAll(scheduler);
    expect(proceed).toHaveBeenCalledOnce();
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should continue with a sibling and reentrant work after a deferred handler throws', () => {
    const { scheduler, queue } = createQueue();
    const sibling = createQueue();
    const failure = new Error('work failed');
    const handled: string[] = [];

    queue.enqueue({ proceed: () => handled.push('first') });
    queue.enqueue({
      proceed() {
        handled.push('failed');
        queue.clear();
        queue.enqueue({ proceed: () => handled.push('last') });
        throw failure;
      }
    });
    queue.enqueue({ proceed: () => handled.push('cleared') });
    sibling.queue.enqueue({ proceed: () => handled.push('sibling') });
    expect(() => scheduler.runCycle()).toThrow(failure);
    expect(Hub.current.queuedCount).toBe(2);
    expect(sibling.scheduler.nextTurnTasks).toHaveLength(1);
    runAll(scheduler, sibling.scheduler);
    expect(handled).toEqual(['first', 'failed', 'sibling', 'last']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should preserve work that has not left the queue when preparation throws', () => {
    const { scheduler, queue } = createQueue();
    const failure = new Error('preparation failed');
    const handled: string[] = [];
    const prepareDispatch = vi
      .fn(() => true)
      .mockImplementationOnce(() => {
        throw failure;
      });

    queue.enqueue({ proceed: () => handled.push('first') });
    queue.enqueue({ prepareDispatch, proceed: () => handled.push('prepared') });
    expect(() => scheduler.runCycle()).toThrow(failure);
    expect(Hub.current.queuedCount).toBe(1);
    runAll(scheduler);
    expect(handled).toEqual(['first', 'prepared']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should continue from the remaining work when resuming reads throws', () => {
    const scheduler = new TurnScheduler();
    const reads = new CycleReads();
    const queue = new WorkQueue(scheduler, Hub.current, reads);
    const failure = new Error('resume failed');
    const handled: number[] = [];

    reads.resume = () => {
      throw failure;
    };

    enqueue(queue, handled, 4097);
    expect(() => runAll(scheduler)).toThrow(failure);
    expect(Hub.current.queuedCount).toBe(1023);
    runAll(scheduler);
    expect(handled).toEqual(Array.from({ length: 4097 }, (_, index) => index));
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should schedule new work after clearing a queue blocked on capacity', () => {
    const { scheduler, queue } = createQueue();
    const proceed = vi.fn();

    queue.enqueue({ prepareDispatch: () => false, proceed });
    runAll(scheduler);
    expect(queue.needsCapacity).toBe(true);
    queue.enqueue({ proceed });
    expect(scheduler.deferredTasks).toHaveLength(0);
    queue.clear();
    queue.resumeDispatch();
    expect(Hub.current.queuedCount).toBe(0);
    queue.enqueue({ proceed });
    runAll(scheduler);
    expect(proceed).toHaveBeenCalledOnce();
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should prepare the replacement when preparation clears the queue', () => {
    const { scheduler, queue } = createQueue();
    const handled: string[] = [];

    queue.enqueue({
      prepareDispatch() {
        queue.clear();
        queue.enqueue({
          prepareDispatch() {
            handled.push('prepare');

            return true;
          },
          proceed: () => handled.push('replacement')
        });

        return true;
      },
      proceed: () => handled.push('cleared')
    });
    runAll(scheduler);
    expect(handled).toEqual(['prepare', 'replacement']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should resume once when capacity returns during the turn', () => {
    const scheduler = new TurnScheduler();
    const queue = new WorkQueue(scheduler, Hub.current, new CycleReads(), () => queue.resumeDispatch());
    const processTurn = vi.spyOn(queue, 'processTurn');
    const prepareDispatch = vi.fn(() => true).mockReturnValueOnce(false);
    const proceed = vi.fn();

    queue.enqueue({ prepareDispatch, proceed });
    runAll(scheduler);
    expect(processTurn).toHaveBeenCalledTimes(2);
    expect(proceed).toHaveBeenCalledOnce();
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should keep the next turn scheduled inside a cycle that ran inline', () => {
    const { scheduler, queue } = createQueue();
    const handled: string[] = [];

    scheduler.failsNext = SchedulerOperation.Defer;
    scheduler.prepareFailure = (task) => task();
    expect(() =>
      queue.enqueue({
        proceed: () => {
          handled.push('first');
          scheduler.now += 2;
          queue.enqueue({ proceed: () => handled.push('second') });
        }
      })
    ).toThrow(scheduler.failure);
    expect(scheduler.nextTurnTasks.length + scheduler.deferredTasks.length).toBeGreaterThan(0);
    runAll(scheduler);
    expect(handled).toEqual(['first', 'second']);
    expect(Hub.current.queuedCount).toBe(0);
  });
});
