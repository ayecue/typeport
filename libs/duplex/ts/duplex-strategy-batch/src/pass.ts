import type { OrderedQueues } from '@typeport/duplex-strategy';

export type BundleGroup =
  | { readonly kind: 'single'; readonly bundle: number; readonly outbox: number }
  | { readonly kind: 'multi'; readonly bundle: number; readonly outboxes: number[] };

/** The order in which a flush sends bundles. An interrupted pass resumes at its next bundle. */
export class BundlePass {
  #singleOutbox: { readonly outbox: number; readonly bundle: number } | undefined;
  #multiBundleOutbox: number | undefined;
  readonly #bundles: number[] = [];
  readonly #order = new Map<number, number>();
  readonly #multiOutboxes = new Map<number, number[]>();
  readonly #readyOrder: number[] = [];
  #next = 0;

  get isActive(): boolean {
    return this.#next < this.#bundles.length;
  }

  reset(): void {
    this.#singleOutbox = undefined;
    this.#multiBundleOutbox = undefined;
    this.#bundles.length = 0;
    this.#order.clear();
    this.#multiOutboxes.clear();
    this.#readyOrder.length = 0;
    this.#next = 0;
  }

  exclude(index: number): void {
    if (!this.isActive) return;
    if (this.#multiBundleOutbox !== undefined) {
      if (this.#multiBundleOutbox === index) this.#next = this.#bundles.length;

      return;
    }

    for (const [bundle, group] of this.#multiOutboxes) {
      const pos = group.indexOf(index);

      if (pos < 0) continue;
      group.splice(pos, 1);
      if (group.length === 0) this.#multiOutboxes.delete(bundle);

      return;
    }
  }

  start(ready: readonly number[], queues: OrderedQueues): void {
    if (this.isActive) return;
    this.#next = 0;
    this.#bundles.length = 0;
    this.#singleOutbox = undefined;
    this.#multiBundleOutbox = undefined;

    if (ready.length === 1) {
      const index = ready[0]!;
      const single = queues.getSingleBundle(index);

      if (single !== undefined) {
        this.#singleOutbox = { outbox: index, bundle: single };

        return;
      }

      this.#order.clear();
      this.#multiBundleOutbox = index;
      queues.visitBundles(index, (bundle) => {
        if (this.#bundles[this.#bundles.length - 1] === bundle) return true;
        if (this.#order.has(bundle)) return false;
        this.#order.set(bundle, this.#bundles.length);
        this.#bundles.push(bundle);

        return true;
      });

      return;
    }

    this.#order.clear();
    this.#multiOutboxes.clear();
    this.#readyOrder.length = queues.length;
    this.#readyOrder.fill(Number.MAX_SAFE_INTEGER);
    for (let position = 0; position < ready.length; position++) {
      const index = ready[position]!;

      if (index < 0 || index >= queues.length) continue;
      this.#readyOrder[index] = position;
      queues.visitBundles(index, (bundle) => {
        if (!this.#order.has(bundle)) {
          this.#order.set(bundle, this.#bundles.length);
          this.#bundles.push(bundle);
        }

        return true;
      });

      const front = queues.getFrontBundle(index);

      if (front === undefined) continue;

      const group = this.#multiOutboxes.get(front);

      if (group === undefined) this.#multiOutboxes.set(front, [index]);
      else group.push(index);
    }
  }

  nextGroup(queues: OrderedQueues): BundleGroup | undefined {
    if (this.#singleOutbox !== undefined) {
      const single = this.#singleOutbox;

      this.#singleOutbox = undefined;

      return { kind: 'single', bundle: single.bundle, outbox: single.outbox };
    }

    if (this.#multiBundleOutbox !== undefined) {
      const bundle = this.#bundles[this.#next];

      if (bundle === undefined) return undefined;
      if (queues.getFrontBundle(this.#multiBundleOutbox) !== bundle) {
        this.#next = this.#bundles.length;

        return undefined;
      }

      this.#next++;

      return { kind: 'single', bundle, outbox: this.#multiBundleOutbox };
    }

    while (this.#next < this.#bundles.length) {
      const bundle = this.#bundles[this.#next++]!;
      const group = this.#multiOutboxes.get(bundle);

      if (group === undefined) continue;
      this.#multiOutboxes.delete(bundle);
      group.sort(
        (a, b) => (this.#readyOrder[a] ?? Number.MAX_SAFE_INTEGER) - (this.#readyOrder[b] ?? Number.MAX_SAFE_INTEGER)
      );

      return { kind: 'multi', bundle, outboxes: group };
    }

    return undefined;
  }

  advance(queues: OrderedQueues, outboxes: readonly number[]): void {
    for (let index = 0; index < outboxes.length; index++) {
      const outbox = outboxes[index]!;
      const head = queues.getFrontBundle(outbox);

      if (head === undefined) continue;

      const order = this.#order.get(head);

      if (order === undefined || order < this.#next) continue;

      const group = this.#multiOutboxes.get(head);

      if (group === undefined) this.#multiOutboxes.set(head, [outbox]);
      else group.push(outbox);
    }
  }
}
