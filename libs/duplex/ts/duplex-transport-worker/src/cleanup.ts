/** Finish every release before propagating the first failure, including a thrown undefined. */
export class Cleanup {
  #failure: { error: unknown } | undefined;

  get hasFailed(): boolean {
    return this.#failure !== undefined;
  }

  run(release: () => void): void {
    try {
      release();
    } catch (error) {
      this.#failure ??= { error };
    }
  }

  throwOnFailure(): void {
    if (this.#failure !== undefined) throw this.#failure.error;
  }
}
