import type { ChildProcess } from 'node:child_process';

export interface ProcessExit {
  readonly code: number | null;
  readonly signal: NodeJS.Signals | null;
  /** True if `stop`, `kill` or `dispose` killed the process. */
  readonly isKilled: boolean;
  /** The reason that the program could not start. */
  readonly error?: Error;
}

/** Observes the end of a child, and kills it at most once. */
export class ExitMonitor {
  readonly exitEvent: Promise<ProcessExit>;
  readonly #child: ChildProcess;
  #isKilled = false;
  #exit: ProcessExit | undefined;

  constructor(child: ChildProcess) {
    this.#child = child;
    this.exitEvent = new Promise((resolve) => {
      const finish = (exit: ProcessExit): void => {
        this.#exit ??= exit;
        resolve(this.#exit);
      };

      child.once('exit', (code, signal) => finish({ code, signal, isKilled: this.#isKilled }));
      child.on('error', (error) => {
        // A failed kill or message also emits an error, while the process still runs.
        if (child.pid !== undefined) return;
        finish({ code: null, signal: null, isKilled: false, error });
      });
      if (child.exitCode === null && child.signalCode === null) return;
      finish({ code: child.exitCode, signal: child.signalCode, isKilled: false });
    });
  }

  get exit(): ProcessExit | undefined {
    return this.#exit;
  }

  kill(): void {
    if (this.#exit !== undefined || this.#child.pid === undefined) return;
    this.#isKilled = this.#child.kill('SIGKILL') || this.#isKilled;
  }

  /** Resolves with undefined if the process still runs after `milliseconds`. */
  async wait(milliseconds: number): Promise<ProcessExit | undefined> {
    let timer: NodeJS.Timeout | undefined;
    const timeout = new Promise<undefined>((resolve) => {
      timer = setTimeout(resolve, milliseconds, undefined);
    });

    try {
      return await Promise.race([this.exitEvent, timeout]);
    } finally {
      clearTimeout(timer);
    }
  }
}
