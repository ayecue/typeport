import { afterEach, describe, expect, it, vi } from 'vitest';

import { Hub } from '../../src/hub/runtime.js';
import { createDispatch, enqueueAll } from '../support/dispatch.js';
import { runAll } from '../support/work-queue.js';

afterEach(() => {
  expect(Hub.current.queuedCount).toBe(0);
});

describe('fragment marks of an endpoint', () => {
  it('should_release_only_the_marks_that_the_endpoint_reserved', () => {
    const { scheduler, transport, first, second, handled, createWork } = createDispatch();
    const mark = first.reserveMark()!;

    second.enqueue(createWork('later'));
    second.releaseMark(mark);
    transport.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual([]);

    first.enqueue(createWork('notification'), mark);
    first.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['notification', 'later']);
  });

  it('should_enqueue_work_last_when_the_mark_belongs_to_another_endpoint', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();
    const mark = first.reserveMark()!;

    first.enqueue(createWork('earlier'));
    second.enqueue(createWork('foreign'), mark);
    first.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['earlier', 'foreign']);
  });

  it('should_release_every_mark_of_a_revoked_endpoint_and_no_others', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();
    const revokedMark = first.reserveMark()!;

    second.enqueue(createWork('between'));
    first.reserveMark();

    const mark = second.reserveMark()!;

    second.enqueue(createWork('last'));
    first.revoke();
    runAll(scheduler);
    expect(handled).toEqual(['between']);

    first.releaseMark(revokedMark);
    second.enqueue(createWork('notification'), mark);
    second.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['between', 'notification', 'last']);
  });

  it('should_ignore_a_mark_that_the_transport_cleared', () => {
    const { scheduler, transport, first, second, handled, createWork } = createDispatch();
    const mark = first.reserveMark()!;

    transport.clear();

    const next = second.reserveMark()!;

    first.enqueue(createWork('work'), mark);
    first.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual([]);
    second.releaseMark(next);
    runAll(scheduler);
    expect(handled).toEqual(['work']);
  });
});

describe('a revoked endpoint', () => {
  it('should_drop_its_queued_work_and_preserve_the_order_of_the_rest', () => {
    const { scheduler, transport, first, second, handled, createWork } = createDispatch();

    second.enqueue(createWork('second'));
    first.enqueue(createWork('dropped'));
    transport.enqueue(createWork('transport'));
    second.enqueue(createWork('last'));
    first.revoke();
    runAll(scheduler);
    expect(handled).toEqual(['second', 'transport', 'last']);
  });

  it('should_drop_work_behind_the_mark_of_another_endpoint', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();
    const mark = second.reserveMark()!;

    first.enqueue(createWork('dropped'));
    second.enqueue(createWork('last'));
    first.revoke();
    second.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['last']);
  });

  it('should_ignore_calls_after_revocation', () => {
    const { scheduler, refreshCapacity, first, second, handled, createWork } = createDispatch();

    second.enqueue(createWork('second'));
    first.revoke();
    first.revoke();
    first.enqueue(createWork('dropped'));
    first.resumeDispatch();
    expect(first.reserveMark()).toBeUndefined();
    expect(first.hasQueuedWork).toBe(false);
    expect(second.hasQueuedWork).toBe(true);
    expect(refreshCapacity).not.toHaveBeenCalled();
    runAll(scheduler);
    expect(handled).toEqual(['second']);
    expect(second.hasQueuedWork).toBe(false);
  });

  it('should_not_transfer_queued_work_to_the_next_registration', () => {
    const { scheduler, transport, first, handled, createWork } = createDispatch();

    first.enqueue(createWork('earlier'));
    first.revoke();
    transport.register().enqueue(createWork('next'));
    runAll(scheduler);
    expect(handled).toEqual(['next']);
  });

  it('should_drop_the_rest_of_its_work_when_a_handler_revokes_it', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();

    first.enqueue({ proceed: () => first.revoke() });
    first.enqueue(createWork('dropped'));
    second.enqueue(createWork('second'));
    runAll(scheduler);
    expect(handled).toEqual(['second']);
  });

  it('should_count_its_work_against_the_item_limit', () => {
    const { scheduler, queue, first, second, handled, createWork } = createDispatch();
    const processTurn = vi.spyOn(queue, 'processTurn');

    enqueueAll(first, createWork('dropped'), 16);
    second.enqueue(createWork('second'));
    first.revoke();
    runAll(scheduler);
    expect(processTurn.mock.results.map(({ value }) => value as number)).toEqual([16, 1]);
    expect(handled).toEqual(['second']);
  });

  it('should_stop_dropping_work_at_the_time_limit', () => {
    const { scheduler, queue, first, createWork } = createDispatch();
    const processTurn = vi.spyOn(queue, 'processTurn');

    vi.spyOn(scheduler, 'getTime').mockImplementation(() => scheduler.now++);
    enqueueAll(first, createWork('dropped'), 3);
    first.revoke();
    scheduler.runCycle();
    expect(processTurn.mock.results.map(({ value }) => value as number)).toEqual([1]);
    expect(queue.readyCount).toBe(2);
    runAll(scheduler);
  });

  it('should_resume_reading_once_its_work_leaves_the_queue', () => {
    const { scheduler, reads, first, handled, createWork } = createDispatch();

    enqueueAll(first, createWork('dropped'), 4097);
    first.revoke();
    expect(reads.pauseState).toBe(true);
    runAll(scheduler);
    expect(reads.pauseState).toBe(false);
    expect(handled).toEqual([]);
  });

  it('should_unblock_the_queue_when_its_work_waits_for_capacity', () => {
    const { scheduler, queue, requestCapacity, refreshCapacity, first, second, handled, createWork } = createDispatch();
    const proceed = vi.fn();

    first.enqueue({ prepareDispatch: () => false, proceed });
    second.enqueue(createWork('second'));
    runAll(scheduler);
    expect(requestCapacity).toHaveBeenCalledOnce();
    expect(handled).toEqual([]);

    first.revoke();
    expect(queue.needsCapacity).toBe(false);
    expect(refreshCapacity).toHaveBeenCalledOnce();
    runAll(scheduler);
    expect(handled).toEqual(['second']);
    expect(proceed).not.toHaveBeenCalled();
  });

  it('should_leave_the_queue_blocked_by_the_work_of_another_endpoint', () => {
    const { scheduler, queue, first, second, handled } = createDispatch();
    let hasCapacity = false;

    second.enqueue({ prepareDispatch: () => hasCapacity, proceed: () => handled.push('second') });
    runAll(scheduler);
    first.revoke();
    expect(queue.needsCapacity).toBe(true);
    expect(scheduler.deferredTasks).toHaveLength(0);

    hasCapacity = true;
    second.resumeDispatch();
    runAll(scheduler);
    expect(handled).toEqual(['second']);
  });

  it.each([true, false])('should_drop_work_whose_preparation_revokes_the_endpoint (ready %s)', (isReady) => {
    const { scheduler, requestCapacity, first, second, handled, createWork } = createDispatch();
    const proceed = vi.fn();

    first.enqueue({
      prepareDispatch() {
        first.revoke();

        return isReady;
      },
      proceed
    });
    second.enqueue(createWork('second'));
    runAll(scheduler);
    expect(proceed).not.toHaveBeenCalled();
    expect(requestCapacity).not.toHaveBeenCalled();
    expect(handled).toEqual(['second']);
  });
});
