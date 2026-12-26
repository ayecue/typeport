/** Wakes its current waiters at once. */
export class Signal {
  #waiters = new Set<() => void>();

  notify(): void {
    const waiters = this.#waiters;

    this.#waiters = new Set();
    for (const resume of waiters) resume();
  }

  /** Resolves at the next notification, after `timeout` milliseconds or once `cancellation` aborts. */
  wait(cancellation: AbortSignal, timeout?: number): Promise<void> {
    if (cancellation.aborted) return Promise.resolve();

    return new Promise((resolve) => {
      const resume = (): void => {
        this.#waiters.delete(resume);
        clearTimeout(timer);
        cancellation.removeEventListener('abort', resume);
        resolve();
      };

      const timer = timeout === undefined ? undefined : setTimeout(resume, timeout);

      this.#waiters.add(resume);
      cancellation.addEventListener('abort', resume, { once: true });
    });
  }
}
