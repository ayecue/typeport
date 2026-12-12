import { describe, expect, it } from 'vitest';

import { Hub } from '../../src/index.js';
import { WorkQueue } from '../../src/transport/work-queue.js';
import { CycleDriver, enqueue, runAll } from '../support/work-queue.js';

describe('processing', () => {
  it('should handle what a transport read once its batch was read, in the order it came', () => {
    const driver = new CycleDriver();
    const workQueue = new WorkQueue(driver, Hub.current);
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 3);

    const before = handledItems.length;

    Hub.current.processAfterBatch(workQueue);
    expect(before).toBe(0);
    expect(handledItems).toEqual([0, 1, 2]);
    runAll(driver);
  });

  it('should handle at most its budget in a cycle and go on after other work', () => {
    const driver = new CycleDriver();
    const workQueue = new WorkQueue(driver, Hub.current);
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 1500);
    Hub.current.processAfterBatch(workQueue);
    driver.runCycle();

    const firstCycle = handledItems.length;
    const laterTaskCount = driver.later.length;

    driver.runCycle();
    expect(firstCycle).toBe(1024);
    expect(laterTaskCount).toBe(1);
    expect(handledItems.length).toBe(1500);
  });

  it('should stop reading while too much waits to be handled', () => {
    const driver = new CycleDriver();
    const workQueue = new WorkQueue(driver, Hub.current);
    const handledItems: number[] = [];

    enqueue(workQueue, handledItems, 5000);
    Hub.current.processAfterBatch(workQueue);

    const pauseState = driver.pauseState;

    runAll(driver);
    expect(pauseState).toBe(true);
    expect(driver.pauseState).toBe(false);
    expect(handledItems.length).toBe(5000);
  });

  it('should take turns between transports and stop reading only the busy one', () => {
    const busyDriver = new CycleDriver();
    const calmDriver = new CycleDriver();
    const busy = new WorkQueue(busyDriver, Hub.current);
    const calm = new WorkQueue(calmDriver, Hub.current);
    const busyHandledItems: number[] = [];
    const calmHandledItems: number[] = [];

    enqueue(busy, busyHandledItems, 5000);
    enqueue(calm, calmHandledItems, 1);
    Hub.current.processAfterBatch(calm);

    const pauseStates = [busyDriver.pauseState, calmDriver.pauseState];

    busyDriver.runCycle();
    expect(pauseStates).toEqual([true, false]);
    expect(calmHandledItems).toEqual([0]);
    runAll(busyDriver, calmDriver);
    expect(busyHandledItems.length).toBe(5000);
    expect(Hub.current.queuedCount).toBe(0);
  });

  it('should delay work only behind the notifications in fragments that began before it', () => {
    const driver = new CycleDriver();
    const workQueue = new WorkQueue(driver, Hub.current);
    const [first, second] = [{}, {}];
    const items: number[] = [];

    workQueue.addFragmentMark(first);
    workQueue.enqueue({ proceed: () => items.push(1) });
    workQueue.addFragmentMark(second);
    workQueue.enqueue({ proceed: () => items.push(2) });
    workQueue.removeFragmentMark(first);
    runAll(driver);

    const beforeSecond = [...items];

    workQueue.removeFragmentMark(second);
    runAll(driver);
    expect(beforeSecond).toEqual([1]);
    expect(items).toEqual([1, 2]);
    expect(workQueue.hasWork).toBe(false);
  });

  it('should put the work of a reassembled notification in the place of its first fragment', () => {
    const driver = new CycleDriver();
    const workQueue = new WorkQueue(driver, Hub.current);
    const [first, second] = [{}, {}];
    const items: string[] = [];

    workQueue.addFragmentMark(first);
    workQueue.addFragmentMark(second);
    workQueue.enqueue({ proceed: () => items.push('later') });
    workQueue.fillFragmentMark(second);
    workQueue.enqueue({ proceed: () => items.push('second') });
    workQueue.removeFragmentMark(second);
    runAll(driver);

    const beforeFirst = [...items];

    workQueue.fillFragmentMark(first);
    workQueue.enqueue({ proceed: () => items.push('first') });
    workQueue.removeFragmentMark(first);
    runAll(driver);
    expect(beforeFirst).toEqual([]);
    expect(items).toEqual(['first', 'second', 'later']);
  });
});
