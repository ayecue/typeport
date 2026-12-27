import { type DeliveryStrategy, type DeliverySubmission, Selection } from '@typeport/duplex-strategy';

export class ManualExpiry implements DeliveryStrategy<number, boolean> {
  readonly deadline = 5;
  readonly advances: number[] = [];
  #pending: symbol | undefined;
  #ready = false;

  get isReady(): boolean {
    return this.#ready && this.#pending !== undefined;
  }

  getStats(): boolean {
    return this.#pending !== undefined;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    submission.store((handle) => {
      this.#pending = handle;
    }, this.#pending);
  }

  advance(now: number, discard: (id: symbol) => void): void {
    this.advances.push(now);
    if (now < 100 || this.#pending === undefined) return;
    discard(this.#pending);
    this.#pending = undefined;
  }

  select(include: (handle: symbol) => Selection): void {
    if (this.#pending === undefined || include(this.#pending) !== Selection.Accepted) return;
    this.#pending = undefined;
  }

  flush(): void {
    this.#ready = true;
  }

  invalidate(): symbol | undefined {
    const pending = this.#pending;

    this.#pending = undefined;

    return pending;
  }

  release(): void {
    this.#pending = undefined;
  }
}

/** Keeps one replaceable frame and a deadline that no operation changes. */
export class FixedDeadline implements DeliveryStrategy<number, number> {
  readonly deadline = 10;
  readonly #isReady: boolean;
  #pending: symbol | undefined;
  #commitCount = 0;
  advanceCount = 0;
  onAdvance: (() => void) | undefined;

  constructor(isReady = false) {
    this.#isReady = isReady;
  }

  get isReady(): boolean {
    return this.#isReady && this.#pending !== undefined;
  }

  getStats(): number {
    return this.#commitCount;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    submission.store((handle) => {
      this.#pending = handle;
    }, this.#pending);
  }

  advance(): void {
    if (++this.advanceCount > 16) throw new Error('An overdue strategy kept the scheduler busy');
    this.onAdvance?.();
  }

  select(include: (handle: symbol) => Selection): void {
    if (this.#pending === undefined || include(this.#pending) !== Selection.Accepted) return;
    this.#pending = undefined;
    this.#commitCount++;
  }

  flush(): void {}

  invalidate(): undefined {
    return undefined;
  }

  release(): void {
    this.#pending = undefined;
  }
}

/** Each advance makes one frame ready. */
export class AdvanceQueue implements DeliveryStrategy<number, number> {
  deadline = 10;
  selectionDeadline = 10;
  readonly #frames: symbol[] = [];
  #commitCount = 0;
  isReady = false;
  onAdvance: (() => void) | undefined;

  getStats(): number {
    return this.#commitCount;
  }

  bind(_: symbol, limit: number): number {
    return limit;
  }

  submit(submission: DeliverySubmission): void {
    submission.store((handle) => this.#frames.push(handle));
  }

  advance(): void {
    this.isReady = this.#frames.length > 0;
    this.onAdvance?.();
  }

  select(include: (handle: symbol) => Selection): void {
    const first = this.#frames[0];

    if (first === undefined || include(first) !== Selection.Accepted) return;
    this.#frames.shift();
    this.deadline = this.selectionDeadline;
    this.isReady = false;
    this.#commitCount++;
  }

  flush(): void {}

  invalidate(): undefined {
    return undefined;
  }

  release(): void {
    this.#frames.length = 0;
  }
}
