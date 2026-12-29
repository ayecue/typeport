export interface Scheduler {
  /** Schedules a continuation in the current turn. */
  defer(task: () => void): void;
  /** Schedules work on the next event-loop turn. */
  scheduleNextTurn(task: () => void): void;
  scheduleInterval(period: number, task: () => void): () => void;
  scheduleTimeout(delay: number, task: () => void): () => void;
  getTime(): number;
}
