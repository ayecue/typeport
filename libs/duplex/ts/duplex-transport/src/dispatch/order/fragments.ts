import type { WorkEntry, WorkOwner } from './entry.js';
import { FragmentMark } from './mark.js';

/**
 * Notifications are dispatched in the order in which they began to arrive, so an incomplete one blocks later work.
 * A request takes its position once it is complete.
 */
export class FragmentOrder {
  #entries: (WorkEntry | FragmentMark)[] = [];

  get isEmpty(): boolean {
    return this.#entries.length === 0;
  }

  reserve(owner: WorkOwner | undefined): FragmentMark {
    const mark = new FragmentMark(owner);

    this.#entries.push(mark);

    return mark;
  }

  /** Inserts the entry after all others if its owner has no such mark. */
  insert(entry: WorkEntry, mark: FragmentMark | undefined): void {
    const index = mark?.matchesOwner(entry.owner) === true ? this.#entries.indexOf(mark) : -1;

    if (index === -1) this.#entries.push(entry);
    else this.#entries.splice(index, 0, entry);
  }

  /** Returns the work that no longer waits for a mark. */
  release(mark: FragmentMark, owner: WorkOwner | undefined): WorkEntry[] {
    if (!mark.matchesOwner(owner)) return [];

    const index = this.#entries.indexOf(mark);

    if (index === -1) return [];
    this.#entries.splice(index, 1);

    return this.#takeReady();
  }

  releaseAll(owner: WorkOwner): WorkEntry[] {
    this.#entries = this.#entries.filter((entry) => !(entry instanceof FragmentMark) || !entry.matchesOwner(owner));

    return this.#takeReady();
  }

  clear(): void {
    this.#entries.length = 0;
  }

  #takeReady(): WorkEntry[] {
    const entries = this.#entries;
    const count = entries.findIndex((entry) => entry instanceof FragmentMark);

    return entries.splice(0, count === -1 ? entries.length : count) as WorkEntry[];
  }
}
