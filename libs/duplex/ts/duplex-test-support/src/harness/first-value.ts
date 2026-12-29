import { type DeliveryStrategy, type DeliverySubmission, Selection } from '@typeport/duplex-strategy';

export class FirstValue implements DeliveryStrategy<number, number> {
  readonly deadline = Infinity;
  #candidate: { binding: symbol; key: number; handle: symbol } | undefined;
  #commitCount = 0;
  get isReady(): boolean {
    return !!this.#candidate;
  }

  getStats(): number {
    return this.#commitCount;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    if (this.#candidate) submission.reject();
    submission.store((handle) => {
      if (this.#candidate) submission.reject();
      this.#candidate = { binding: submission.binding, key: submission.key, handle };
    });
  }

  advance(): void {}
  flush(): void {}
  invalidate(binding: symbol, key: number): symbol | undefined {
    if (this.#candidate?.binding !== binding || this.#candidate.key !== key) return undefined;

    const handle = this.#candidate.handle;

    this.#candidate = undefined;

    return handle;
  }

  select(include: (handle: symbol) => Selection): void {
    if (!this.#candidate || include(this.#candidate.handle) !== Selection.Accepted) return;
    this.#candidate = undefined;
    this.#commitCount++;
  }

  release(binding: symbol): void {
    if (this.#candidate?.binding !== binding) return;
    this.#candidate = undefined;
  }
}
