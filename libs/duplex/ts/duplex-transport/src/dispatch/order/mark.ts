import type { WorkOwner } from './entry.js';

/** Reserves the place of a notification whose fragments are still arriving. */
export class FragmentMark {
  readonly #owner: WorkOwner | undefined;

  constructor(owner: WorkOwner | undefined) {
    this.#owner = owner;
  }

  matchesOwner(owner: WorkOwner | undefined): boolean {
    return this.#owner === owner;
  }
}
