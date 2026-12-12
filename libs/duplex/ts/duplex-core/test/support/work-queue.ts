import { Driver, type Receiver } from '../../src/index.js';
import { WorkQueue } from '../../src/transport/work-queue.js';

export class CycleDriver extends Driver {
  readonly transport = 'memory';
  readonly deferredTasks: (() => void)[] = [];
  readonly later: (() => void)[] = [];
  pauseState = false;

  open(_receiver: Receiver): () => void {
    return () => undefined;
  }

  send(): void {}

  override defer(task: () => void): void {
    this.deferredTasks.push(task);
  }

  override scheduleNextTurn(task: () => void): void {
    this.later.push(task);
  }

  override getTime(): number {
    return 0;
  }

  override pause(): void {
    this.pauseState = true;
  }

  override resume(): void {
    this.pauseState = false;
  }

  runCycle(): void {
    (this.deferredTasks.shift() ?? this.later.shift())?.();
  }
}

export function enqueue(workQueue: WorkQueue, handledItems: number[], count: number): void {
  for (let index = 0; index < count; index++) workQueue.enqueue({ proceed: () => handledItems.push(index) });
}

export function runAll(...drivers: CycleDriver[]): void {
  while (drivers.some((driver) => driver.deferredTasks.length + driver.later.length > 0))
    for (const driver of drivers) driver.runCycle();
}
