import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';

/** Collects garbage without the process having to start with `--expose-gc`. */
export class Collector {
  readonly #collect: () => void;

  constructor() {
    setFlagsFromString('--expose-gc');
    this.#collect = runInNewContext('gc') as () => void;
  }

  /** After dereferencing a WeakRef, the target cannot be collected until the current task ends. */
  async collect(): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise<void>((resolve) => queueMicrotask(resolve));
    this.#collect();
  }
}
