import { RuntimeScheduler, type Scheduler } from '@typeport/duplex-transport';

interface ScheduledTimer {
  readonly period: number | undefined;
  readonly task: () => void;
  at: number;
  active: boolean;
}

/** Buffers deferred promise continuations so a test controls when they run. */
export class DeferredScheduler extends RuntimeScheduler {
  readonly deferredTasks: (() => void)[] = [];

  override defer(task: () => void): void {
    this.deferredTasks.push(task);
  }

  drainDeferred(): void {
    while (this.deferredTasks.length > 0) this.deferredTasks.shift()!();
  }
}

/** Separates deferred continuations, next-turn tasks, virtual timers and a manual clock. */
export class TurnScheduler implements Scheduler {
  readonly deferredTasks: (() => void)[] = [];
  readonly nextTurnTasks: (() => void)[] = [];
  readonly #timers = new Set<ScheduledTimer>();
  now = 0;

  get timerCount(): number {
    return this.#timers.size;
  }

  defer(task: () => void): void {
    this.deferredTasks.push(task);
  }

  scheduleNextTurn(task: () => void): void {
    this.nextTurnTasks.push(task);
  }

  scheduleTimeout(delay: number, task: () => void): () => void {
    const timer: ScheduledTimer = { period: undefined, task, at: this.now + Math.max(delay, 0), active: true };

    this.#timers.add(timer);

    return () => {
      timer.active = false;
      this.#timers.delete(timer);
    };
  }

  scheduleInterval(period: number, task: () => void): () => void {
    const step = Math.max(period, 1);
    const timer: ScheduledTimer = { period: step, task, at: this.now + step, active: true };

    this.#timers.add(timer);

    return () => {
      timer.active = false;
      this.#timers.delete(timer);
    };
  }

  getTime(): number {
    return this.now;
  }

  advanceTime(ms: number): void {
    const target = this.now + Math.max(ms, 0);

    for (;;) {
      let next: ScheduledTimer | undefined;

      for (const timer of this.#timers) {
        if (!timer.active || timer.at > target) continue;
        if (next !== undefined && timer.at >= next.at) continue;
        next = timer;
      }

      if (next === undefined) break;
      this.now = next.at;
      if (next.period === undefined) {
        next.active = false;
        this.#timers.delete(next);
      } else {
        next.at += next.period;
      }

      next.task();
    }

    this.now = target;
  }

  drainDeferred(): void {
    while (this.deferredTasks.length > 0) this.deferredTasks.shift()!();
  }

  runCycle(): void {
    (this.deferredTasks.shift() ?? this.nextTurnTasks.shift())?.();
  }
}

/** Fails to schedule the next continuation or task, optionally after running or accepting it. */
export enum SchedulerOperation {
  Defer,
  NextTurn,
  Timeout
}

export class FailingScheduler extends TurnScheduler {
  readonly failure = new Error('scheduling failed');
  failsNext: SchedulerOperation | undefined;
  prepareFailure: ((task: () => void) => void) | undefined;

  override defer(task: () => void): void {
    this.#tryFail(SchedulerOperation.Defer, task);
    super.defer(task);
  }

  override scheduleNextTurn(task: () => void): void {
    this.#tryFail(SchedulerOperation.NextTurn, task);
    super.scheduleNextTurn(task);
  }

  override scheduleTimeout(delay: number, task: () => void): () => void {
    this.#tryFail(SchedulerOperation.Timeout, task);

    return super.scheduleTimeout(delay, task);
  }

  #tryFail(method: SchedulerOperation, task: () => void): void {
    if (this.failsNext !== method) return;
    this.failsNext = undefined;
    this.prepareFailure?.(task);
    throw this.failure;
  }
}

/** Schedules deferred continuations on the next task queue so scenarios settle between steps. */
export class TaskScheduler extends RuntimeScheduler {
  override defer(task: () => void): void {
    setImmediate(task);
  }
}
