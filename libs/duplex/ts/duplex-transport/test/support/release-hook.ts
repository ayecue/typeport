import { FirstValue } from './first-value.js';

/** Runs user code on the first release, even if it causes further releases. */
export class ReleaseHook extends FirstValue {
  #interrupt: (() => void) | undefined;

  constructor(interrupt: () => void) {
    super();
    this.#interrupt = interrupt;
  }

  override release(binding: symbol): void {
    const interrupt = this.#interrupt;

    this.#interrupt = undefined;
    super.release(binding);
    interrupt?.();
  }
}
