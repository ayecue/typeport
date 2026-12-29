/** Waits until all output is sent. */
export class Drain {
  readonly #isComplete: () => boolean;
  #waiters: Set<(error?: Error) => void> | undefined;

  constructor(isComplete: () => boolean) {
    this.#isComplete = isComplete;
  }

  wait(signal: AbortSignal | undefined): Promise<void> {
    return new Promise<void>((resolve, reject) => {
      const finish = (error?: Error): void => {
        this.#waiters?.delete(finish);
        signal?.removeEventListener('abort', abort);
        if (error === undefined) resolve();
        else reject(error);
      };

      const abort = (): void => finish(signal!.reason);

      (this.#waiters ??= new Set()).add(finish);
      signal?.addEventListener('abort', abort);
      if (!signal?.aborted) return;
      abort();
    });
  }

  check(): void {
    if (!this.#waiters?.size || !this.#isComplete()) return;
    for (const finish of this.#waiters) finish();
  }

  scheduleCheck(): void {
    if (!this.#waiters?.size) return;
    queueMicrotask(() => this.check());
  }

  abort(error: Error): void {
    if (this.#waiters === undefined) return;
    for (const finish of this.#waiters) finish(error);
  }
}
