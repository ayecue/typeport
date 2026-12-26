import { describe, expect, it, vi } from 'vitest';

import { WorkQueue } from '../../src/dispatch/queue.js';
import { Hub } from '../../src/hub/runtime.js';
import { FlushSchedule } from '../../src/output/flush.js';
import { MemoryDriver } from '../support/drivers.js';
import { captureReportedErrors } from '../support/reported-errors.js';
import { FailingScheduler, TurnScheduler } from '../support/scheduler.js';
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

  it('should_flush_at_once_when_another_settle_round_is_not_scheduled', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    schedule.recordWrite(false);
    schedule.recordWrite(false);
    scheduler.failsNext = 'defer';
    scheduler.drainDeferred();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(flushCount).toBe(1);
    schedule.recordWrite(false);
    scheduler.drainDeferred();
    expect(flushCount).toBe(2);
  });

  it('should_keep_the_flush_scheduled_inside_a_task_that_ran_inline', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => {
      if (++flushCount > 1) return;
      schedule.schedule();
    });

    scheduler.failsNext = 'defer';
    scheduler.prepareFailure = (task) => task();
    expect(() => schedule.schedule()).toThrow(scheduler.failure);
    expect(scheduler.deferredTasks).toHaveLength(1);
    schedule.schedule();
    expect(scheduler.deferredTasks).toHaveLength(1);
    scheduler.drainDeferred();
    expect(flushCount).toBe(2);
  });

  it('should_throw_the_error_of_a_task_that_ran_inline', () => {
    const { reportedErrors } = captureReportedErrors();
    const failure = new Error('flush failed');
    const { scheduler, schedule } = createFlushSchedule(() => {
      throw failure;
    });

    scheduler.failsNext = 'defer';
    scheduler.prepareFailure = (task) => task();
    expect(() => schedule.schedule()).toThrow(failure);
    expect(reportedErrors).toEqual([]);
  });

  it('should_flush_once_when_the_scheduler_accepts_the_task_before_failing', () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = 'defer';
    scheduler.prepareFailure = (task) => scheduler.deferredTasks.push(task);
    schedule.schedule();
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure]);
    scheduler.drainDeferred();
    expect(flushCount).toBe(1);
  });

  it('should_flush_once_when_scheduling_fails_twice', async () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = 'defer';
    schedule.schedule();
    scheduler.failsNext = 'defer';
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure, scheduler.failure]);
    expect(flushCount).toBe(0);
    await Promise.resolve();
    expect(flushCount).toBe(1);
  });

  it('should_leave_the_flush_to_a_later_schedule_that_succeeds', async () => {
    let flushCount = 0;
    const { scheduler, schedule } = createFlushSchedule(() => flushCount++);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = 'defer';
    schedule.schedule();
    schedule.schedule();
    expect(reportedErrors).toEqual([scheduler.failure]);
    await Promise.resolve();
    expect(flushCount).toBe(0);
    scheduler.drainDeferred();
    expect(flushCount).toBe(1);
  });

  it('should_not_flush_after_the_schedule_is_cleared', async () => {
    const flush = vi.fn();
    const { scheduler, schedule } = createFlushSchedule(flush);
    const { reportedErrors } = captureReportedErrors(scheduler.failure);

    scheduler.failsNext = 'defer';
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

  it('should_process_the_waiting_work_with_the_next_work', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const handled: string[] = [];

    scheduler.failsNext = 'defer';
    queue.enqueue({ proceed: () => handled.push('first') });
    expect(reportedErrors).toEqual([scheduler.failure]);
    queue.enqueue({ proceed: () => handled.push('second') });
    runAll(scheduler);
    expect(handled).toEqual(['first', 'second']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should_process_the_work_of_a_sibling_with_the_scheduler_of_the_sibling', () => {
    const { scheduler, queue } = createQueue();
    const { reportedErrors } = captureReportedErrors(scheduler.failure);
    const siblingScheduler = new TurnScheduler();
    const sibling = new WorkQueue(siblingScheduler, Hub.current, new CycleReads());
    const handled: string[] = [];

    Hub.current.beginEvent();
    queue.enqueue({ proceed: () => handled.push('first') });
    queue.enqueue({ proceed: () => handled.push('second') });
    sibling.enqueue({ proceed: () => handled.push('sibling') });
    scheduler.failsNext = 'defer';
    Hub.current.endEvent();
    expect(reportedErrors).toEqual([scheduler.failure]);
    expect(scheduler.deferredTasks).toHaveLength(0);
    expect(siblingScheduler.deferredTasks).toHaveLength(1);
    runAll(siblingScheduler);
    expect(handled).toEqual(['first', 'second', 'sibling']);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should_finish_the_event_and_continue_when_the_next_turn_is_not_scheduled', () => {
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

  it('should_preserve_the_error_of_a_receiver', () => {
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

    scheduler.failsNext = 'defer';
    expect(receive).toThrow(failure);
    expect(reportedErrors).toEqual([scheduler.failure]);
    Hub.current.processAfterBatch(queue);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should_throw_the_error_of_a_cycle_that_ran_inline', () => {
    const { reportedErrors } = captureReportedErrors();
    const { scheduler, queue } = createQueue();
    const failure = new Error('work failed');

    scheduler.failsNext = 'defer';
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

  it('should_continue_with_a_sibling_and_reentrant_work_after_a_deferred_handler_throws', () => {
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

  it('should_preserve_work_that_has_not_left_the_queue_when_preparation_throws', () => {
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

  it('should_continue_from_the_remaining_work_when_resuming_reads_throws', () => {
    const scheduler = new TurnScheduler();
    const reads = new CycleReads();
    const queue = new WorkQueue(scheduler, Hub.current, reads);
    const failure = new Error('resume failed');
    const handled: number[] = [];

    reads.resumeReading = () => {
      throw failure;
    };

    enqueue(queue, handled, 4097);
    expect(() => runAll(scheduler)).toThrow(failure);
    expect(Hub.current.queuedCount).toBe(1023);
    runAll(scheduler);
    expect(handled).toEqual(Array.from({ length: 4097 }, (_, index) => index));
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should_schedule_new_work_after_clearing_a_queue_blocked_on_capacity', () => {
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

  it('should_prepare_the_replacement_when_preparation_clears_the_queue', () => {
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

  it('should_resume_once_when_capacity_returns_during_the_turn', () => {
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

  it('should_keep_the_next_turn_scheduled_inside_a_cycle_that_ran_inline', () => {
    const { scheduler, queue } = createQueue();
    const handled: string[] = [];

    scheduler.failsNext = 'defer';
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
