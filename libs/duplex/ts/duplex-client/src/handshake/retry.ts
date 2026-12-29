/** Counts the health checks that pass before the provider replies to the Open. */
export class HandshakeRetry {
  readonly #closeThreshold: number | undefined;
  #missedChecks = 0;

  constructor(closeThreshold: number | undefined) {
    this.#closeThreshold = closeThreshold;
  }

  get isEnabled(): boolean {
    return this.#closeThreshold !== undefined;
  }

  /** Returns false once the Open timed out. */
  recordCheck(): boolean {
    this.#missedChecks++;

    return this.#closeThreshold === undefined || this.#missedChecks <= this.#closeThreshold;
  }

  reset(): void {
    this.#missedChecks = 0;
  }
}
