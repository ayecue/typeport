import type { OrderedFrames } from '@typeport/duplex-strategy';

/** The order in which a flush sends bundles. An interrupted pass resumes at its next bundle. */
export class BundlePass<T extends OrderedFrames<unknown>> {
  readonly #bundles: number[] = [];
  readonly #order = new Map<number, number>();
  readonly #rank = new Map<T, number>();
  readonly #groups = new Map<number, T[]>();
  #next = 0;

  constructor(ready: readonly T[]) {
    ready.forEach((outbox, at) => {
      this.#rank.set(outbox, at);
      for (let index = outbox.firstRunIndex; index < outbox.runs.length; index++) {
        const { bundle } = outbox.runs[index]!;

        if (this.#order.has(bundle)) continue;
        this.#order.set(bundle, this.#bundles.length);
        this.#bundles.push(bundle);
      }

      this.#add(outbox);
    });
  }

  get isComplete(): boolean {
    return this.#next === this.#bundles.length;
  }

  exclude(outbox: T): void {
    for (const [bundle, group] of this.#groups) {
      const index = group.indexOf(outbox);

      if (index < 0) continue;
      group.splice(index, 1);
      if (!group.length) this.#groups.delete(bundle);

      return;
    }
  }

  nextGroup(): T[] | undefined {
    while (!this.isComplete) {
      const bundle = this.#bundles[this.#next++]!;
      const group = this.#groups.get(bundle);

      if (group === undefined) continue;

      this.#groups.delete(bundle);

      return group.sort((a, b) => this.#rank.get(a)! - this.#rank.get(b)!);
    }

    return undefined;
  }

  advance(group: readonly T[]): void {
    for (const outbox of group) this.#add(outbox);
  }

  #add(outbox: T): void {
    const front = outbox.frontRun;

    if (front === undefined || (this.#order.get(front.bundle) ?? -1) < this.#next) return;

    const group = this.#groups.get(front.bundle);

    if (group === undefined) this.#groups.set(front.bundle, [outbox]);
    else group.push(outbox);
  }
}
