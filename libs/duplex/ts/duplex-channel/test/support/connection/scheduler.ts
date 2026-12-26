import { RuntimeScheduler } from '@typeport/duplex-transport';
import { vi } from 'vitest';

/** Runs the interval's task before it returns the cancellation. */
export class SynchronousIntervalScheduler extends RuntimeScheduler {
  readonly cancel = vi.fn<() => void>();
  handleInterval: (() => void) | undefined;

  override scheduleInterval(_period: number, task: () => void): () => void {
    task();
    this.handleInterval?.();

    return this.cancel;
  }
}
