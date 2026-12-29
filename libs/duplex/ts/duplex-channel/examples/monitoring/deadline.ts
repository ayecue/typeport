export class Deadline {
  readonly #endMs: number;

  constructor(durationMs: number) {
    this.#endMs = performance.now() + durationMs;
  }

  get isExpired(): boolean {
    return !(this.#endMs > performance.now());
  }

  /** The timer prevents the process from exiting: an awaited shutdown would otherwise end with it, before the deadline. */
  wait(delayMs: number): Promise<void> {
    const remainingMs = Math.max(0, this.#endMs - performance.now());

    return new Promise((resolve) => setTimeout(resolve, Math.min(delayMs, remainingMs)));
  }
}
