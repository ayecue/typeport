import { describe, expect, it } from 'vitest';

import { Hub } from '../../src/hub/runtime.js';
import { WorkQueue } from '../../src/dispatch/queue.js';
import { TurnScheduler } from '../support/scheduler.js';
import { CycleReads, enqueue, runAll } from '../support/work-queue.js';

describe('processing', () => {
  it('should_dispatch_work_in_read_order_after_the_batch_is_read', () => {
    const scheduler = new TurnScheduler();
    const workQueue = new WorkQueue(scheduler, Hub.current, new CycleReads());
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 3);

    const before = handledItems.length;

    Hub.current.processAfterBatch(workQueue);
    expect(before).toBe(0);
    expect(handledItems).toEqual([0, 1, 2]);
    runAll(scheduler);
  });

  it('should_yield_between_cycles_at_the_work_budget', () => {
    const scheduler = new TurnScheduler();
    const workQueue = new WorkQueue(scheduler, Hub.current, new CycleReads());
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 1500);
    Hub.current.processAfterBatch(workQueue);
    scheduler.runCycle();

    const firstCycle = handledItems.length;
    const laterTaskCount = scheduler.nextTurnTasks.length;

    scheduler.runCycle();
    expect(firstCycle).toBe(1024);
    expect(laterTaskCount).toBe(1);
    expect(handledItems.length).toBe(1500);
  });

  it('should_pause_reads_when_queued_work_exceeds_the_limit', () => {
    const scheduler = new TurnScheduler();
    const reads = new CycleReads();
    const workQueue = new WorkQueue(scheduler, Hub.current, reads);
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 5000);
    Hub.current.processAfterBatch(workQueue);

    const pauseState = reads.pauseState;

    runAll(scheduler);
    expect(pauseState).toBe(true);
    expect(reads.pauseState).toBe(false);
    expect(handledItems.length).toBe(5000);
  });

  it.each([true, false])('should_yield_to_another_transport_after_a_slow_handler_deferred_%s', (deferred) => {
    const hub = Hub.current;
    const scheduler = new TurnScheduler();
    const busy = new WorkQueue(scheduler, hub, new CycleReads());
    const otherScheduler = new TurnScheduler();
    const other = new WorkQueue(otherScheduler, hub, new CycleReads());
    const handled: string[] = [];

    if (!deferred) hub.beginEvent();
    busy.enqueue({
      proceed() {
        handled.push('expensive');
        scheduler.now++;
      }
    });
    busy.enqueue({ proceed: () => handled.push('later') });
    other.enqueue({ proceed: () => handled.push('other') });
    hub.processAfterBatch(busy);
    if (!deferred) hub.endEvent();

    const first = handled.slice();

    // A read before the scheduled continuation must not restart the budget.
    hub.processAfterBatch(busy);
    if (deferred) scheduler.runCycle();

    const beforeContinuation = handled.slice();

    runAll(scheduler, otherScheduler);
    expect(first).toEqual(['expensive']);
    expect(beforeContinuation).toEqual(first);
    expect(handled).toEqual(['expensive', 'other', 'later']);
    expect(hub.queuedCount).toBe(0);
  });

  it('should_run_tasks_queued_by_flush_after_other_outer_event_tasks', () => {
    const hub = Hub.current;
    const calls: string[] = [];

    hub.beginEvent();
    hub.scheduleAfterEvent(() => {
      calls.push('first');
      hub.scheduleAfterEvent(() => calls.push('later'));
    });
    hub.beginEvent();
    hub.scheduleAfterEvent(() => calls.push('second'));
    hub.endEvent();
    expect(calls).toEqual([]);
    hub.endEvent();
    expect(calls).toEqual(['first', 'second', 'later']);
  });

  it('should_share_the_time_budget_across_drivers_with_different_clock_origins', () => {
    const hub = Hub.current;
    const firstScheduler = new TurnScheduler();
    const secondScheduler = new TurnScheduler();
    const first = new WorkQueue(firstScheduler, hub, new CycleReads());
    const second = new WorkQueue(secondScheduler, hub, new CycleReads());
    const calls: string[] = [];
    let time = 0;

    firstScheduler.getTime = () => time;
    secondScheduler.getTime = () => time + 100;
    hub.beginEvent();
    first.enqueue({
      proceed() {
        calls.push('first');
        time += 0.75;
      }
    });
    second.enqueue({
      proceed() {
        calls.push('second');
        time += 0.25;
      }
    });
    second.enqueue({ proceed: () => calls.push('next cycle') });
    hub.processAfterBatch(first);
    hub.endEvent();

    const firstCycle = calls.slice();

    runAll(firstScheduler, secondScheduler);
    expect(firstCycle).toEqual(['first', 'second']);
    expect(calls).toEqual(['first', 'second', 'next cycle']);
  });

  it('should_rotate_transports_and_pause_reads_only_on_the_busy_transport', () => {
    const busyScheduler = new TurnScheduler();
    const calmScheduler = new TurnScheduler();
    const busyReads = new CycleReads();
    const calmReads = new CycleReads();
    const busy = new WorkQueue(busyScheduler, Hub.current, busyReads);
    const calm = new WorkQueue(calmScheduler, Hub.current, calmReads);
    const busyHandledItems: number[] = [];
    const calmHandledItems: number[] = [];

    enqueue(busy, busyHandledItems, 5000);
    enqueue(calm, calmHandledItems, 1);
    Hub.current.processAfterBatch(calm);

    const pauseStates = [busyReads.pauseState, calmReads.pauseState];

    busyScheduler.runCycle();
    expect(pauseStates).toEqual([true, false]);
    expect(calmHandledItems).toEqual([0]);
    runAll(busyScheduler, calmScheduler);
    expect(busyHandledItems.length).toBe(5000);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should_defer_work_only_for_earlier_fragmented_notifications', () => {
    const scheduler = new TurnScheduler();
    const workQueue = new WorkQueue(scheduler, Hub.current, new CycleReads());
    const items: number[] = [];

    const first = workQueue.reserveMark();

    workQueue.enqueue({ proceed: () => items.push(1) });

    const second = workQueue.reserveMark();

    workQueue.enqueue({ proceed: () => items.push(2) });
    workQueue.releaseMark(first);
    runAll(scheduler);

    const beforeSecond = [...items];

    workQueue.releaseMark(second);
    runAll(scheduler);
    expect(beforeSecond).toEqual([1]);
    expect(items).toEqual([1, 2]);
    expect(workQueue.hasWork).toBe(false);
  });

  it('should_dispatch_reassembled_notifications_at_the_first_fragment_position', () => {
    const scheduler = new TurnScheduler();
    const workQueue = new WorkQueue(scheduler, Hub.current, new CycleReads());
    const items: string[] = [];

    const first = workQueue.reserveMark();
    const second = workQueue.reserveMark();

    workQueue.enqueue({ proceed: () => items.push('later') });
    workQueue.enqueue({ proceed: () => items.push('second') }, second);
    workQueue.releaseMark(second);
    runAll(scheduler);

    const beforeFirst = [...items];

    workQueue.enqueue({ proceed: () => items.push('first') }, first);
    workQueue.releaseMark(first);
    runAll(scheduler);
    expect(beforeFirst).toEqual([]);
    expect(items).toEqual(['first', 'second', 'later']);
  });

  it('should_insert_only_the_work_of_a_completed_notification_at_its_mark', () => {
    const scheduler = new TurnScheduler();
    const workQueue = new WorkQueue(scheduler, Hub.current, new CycleReads());
    const items: string[] = [];
    const mark = workQueue.reserveMark();

    workQueue.enqueue({ proceed: () => items.push('earlier') });
    workQueue.enqueue({ proceed: () => items.push('notification') }, mark);
    // Another channel can receive work while the notification is decoded.
    workQueue.enqueue({ proceed: () => items.push('later') });
    workQueue.releaseMark(mark);
    workQueue.releaseMark(mark);
    runAll(scheduler);
    expect(items).toEqual(['notification', 'earlier', 'later']);
  });
});
