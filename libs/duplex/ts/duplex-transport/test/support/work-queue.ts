import type { ReadControl } from '../../src/dispatch/pressure.js';
import { WorkQueue } from '../../src/dispatch/queue.js';
import { TurnScheduler } from './scheduler.js';

export class CycleReads implements ReadControl {
  pauseState = false;

  pauseReading(): void {
    this.pauseState = true;
  }

  resumeReading(): void {
    this.pauseState = false;
  }
}

export function enqueue(workQueue: WorkQueue, handledItems: number[], count: number): void {
  for (let index = 0; index < count; index++) workQueue.enqueue({ proceed: () => handledItems.push(index) });
}

export function runAll(...schedulers: TurnScheduler[]): void {
  while (schedulers.some((scheduler) => scheduler.deferredTasks.length + scheduler.nextTurnTasks.length > 0))
    for (const scheduler of schedulers) scheduler.runCycle();
}
