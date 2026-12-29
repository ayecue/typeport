import { afterEach, describe, expect, it, vi } from 'vitest';

import { Hub } from '../../src/hub/runtime.js';
import { createDispatch, enqueueAll } from '../support/dispatch.js';
import { runAll } from '../support/work-queue.js';

afterEach(() => {
  expect(Hub.current.queuedCount).toBe(0);
});

describe('fragment marks of an endpoint', () => {
  it('should release only the marks that the endpoint reserved', () => {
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

  it('should enqueue work last when the mark belongs to another endpoint', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();
    const mark = first.reserveMark()!;

    first.enqueue(createWork('earlier'));
    second.enqueue(createWork('foreign'), mark);
    first.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['earlier', 'foreign']);
  });

  it('should release every mark of a revoked endpoint and no others', () => {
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

  it('should ignore a mark that the transport cleared', () => {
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
  it('should drop its queued work and preserve the order of the rest', () => {
    const { scheduler, transport, first, second, handled, createWork } = createDispatch();

    second.enqueue(createWork('second'));
    first.enqueue(createWork('dropped'));
    transport.enqueue(createWork('transport'));
    second.enqueue(createWork('last'));
    first.revoke();
    runAll(scheduler);
    expect(handled).toEqual(['second', 'transport', 'last']);
  });

  it('should drop work behind the mark of another endpoint', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();
    const mark = second.reserveMark()!;

    first.enqueue(createWork('dropped'));
    second.enqueue(createWork('last'));
    first.revoke();
    second.releaseMark(mark);
    runAll(scheduler);
    expect(handled).toEqual(['last']);
  });

  it('should ignore calls after revocation', () => {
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

  it('should not transfer queued work to the next registration', () => {
    const { scheduler, transport, first, handled, createWork } = createDispatch();

    first.enqueue(createWork('earlier'));
    first.revoke();
    transport.register().enqueue(createWork('next'));
    runAll(scheduler);
    expect(handled).toEqual(['next']);
  });

  it('should drop the rest of its work when a handler revokes it', () => {
    const { scheduler, first, second, handled, createWork } = createDispatch();

    first.enqueue({ proceed: () => first.revoke() });
    first.enqueue(createWork('dropped'));
    second.enqueue(createWork('second'));
    runAll(scheduler);
    expect(handled).toEqual(['second']);
  });

  it('should count its work against the item limit', () => {
    const { scheduler, queue, first, second, handled, createWork } = createDispatch();
    const processTurn = vi.spyOn(queue, 'processTurn');

    enqueueAll(first, createWork('dropped'), 16);
    second.enqueue(createWork('second'));
    first.revoke();
    runAll(scheduler);
    expect(processTurn.mock.results.map(({ value }) => value as number)).toEqual([16, 1]);
    expect(handled).toEqual(['second']);
  });

  it('should stop dropping work at the time limit', () => {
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

  it('should resume reading once its work leaves the queue', () => {
    const { scheduler, reads, first, handled, createWork } = createDispatch();

    enqueueAll(first, createWork('dropped'), 4097);
    first.revoke();
    expect(reads.pauseState).toBe(true);
    runAll(scheduler);
    expect(reads.pauseState).toBe(false);
    expect(handled).toEqual([]);
  });

  it('should unblock the queue when its work waits for capacity', () => {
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

  it('should leave the queue blocked by the work of another endpoint', () => {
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

  it.each([true, false])('should drop work whose preparation revokes the endpoint (ready %s)', (isReady) => {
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
