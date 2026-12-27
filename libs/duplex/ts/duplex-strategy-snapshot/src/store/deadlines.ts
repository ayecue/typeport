import type { Slot } from './slot.js';

/**
 * Each slot in a partial flush has a leaf. Internal nodes store the earlier
 * of their two children, so changes affect only one path to the root.
 */
export class DeadlineIndex {
  readonly #times: number[];
  readonly #available: number[] = [];
  #eligible = 0;

  constructor(slots: ReadonlySet<Slot>) {
    let first = 1;

    while (first <= slots.size) first *= 2;

    const times = new Array<number>(2 * first);
    let leaf = first;

    for (const slot of slots) {
      slot.leaf = leaf;
      times[leaf++] = slot.deadline;
      if (!slot.eligible) continue;
      this.#eligible++;
    }

    for (; leaf < times.length; leaf++) {
      this.#available.push(leaf);
      times[leaf] = Infinity;
    }

    for (let i = first - 1; i > 0; i--) times[i] = Math.min(times[2 * i]!, times[2 * i + 1]!);
    this.#times = times;
  }

  get earliest(): number {
    return this.#times[1]!;
  }

  get isReady(): boolean {
    return this.#eligible > 0;
  }

  insert(slot: Slot): boolean {
    const leaf = this.#available.pop();

    if (leaf === undefined) return false;
    slot.leaf = leaf;
    this.update(leaf, slot.deadline);

    return true;
  }

  removeEligible(slot: Slot): void {
    this.update(slot.leaf, Infinity);
    this.#available.push(slot.leaf);
    this.#eligible--;
  }

  update(index: number, deadline: number): void {
    const times = this.#times;

    while (times[index] !== deadline) {
      times[index] = deadline;
      index = Math.floor(index / 2);
      if (!index) break;
      deadline = Math.min(times[2 * index]!, times[2 * index + 1]!);
    }
  }
}
