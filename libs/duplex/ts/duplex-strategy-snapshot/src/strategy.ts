import type { DeliveryStrategy, Offer, Selection } from '@typeport/duplex-strategy';
import { LimitChecks, type SnapshotLimits, type SnapshotOptions } from './limits.js';
import { snapshot, type DeliveryPolicy } from './policy.js';
import type { SnapshotStats } from './stats.js';
import { Store } from './store/values.js';

export class Snapshots implements DeliveryStrategy<SnapshotOptions, SnapshotStats> {
  readonly #policy: DeliveryPolicy;
  readonly #limits: SnapshotLimits;
  readonly #store: Store;

  constructor(limits: SnapshotLimits, policy: DeliveryPolicy = snapshot) {
    if (typeof policy !== 'function') throw new TypeError('Expected a delivery policy');
    this.#limits = LimitChecks.copyValid(limits);
    this.#policy = policy;
    this.#store = new Store(this.#limits);
  }

  get pendingBytes(): number {
    return this.#store.pendingBytes;
  }

  get deadline(): number {
    return this.#store.deadline;
  }

  get isReady(): boolean {
    return this.#store.isReady;
  }

  getStats(): SnapshotStats {
    return this.#store.getStats();
  }

  bind(id: symbol, options: SnapshotOptions): number {
    const limits = LimitChecks.copyValid(options.limits);
    const { interval, maxAge } = options;
    const accepted: SnapshotOptions = { interval, maxAge, limits };

    if (this.#store.hasBinding(id) || !LimitChecks.accepts(this.#limits, accepted))
      throw new RangeError('Invalid or duplicate snapshot binding');
    this.#store.addBinding(id, accepted);

    return limits.updateBytes;
  }

  offer(offer: Offer): void {
    this.#store.offer(offer, this.#policy);
  }

  advance(now: number, discard: (id: symbol) => void): void {
    this.#store.advance(now, discard);
  }

  flush(id: symbol): void {
    this.#store.flush(id);
  }

  invalidate(id: symbol, key: number): symbol | undefined {
    return this.#store.invalidate(id, key);
  }

  release(id: symbol): void {
    this.#store.release(id);
  }

  select(include: (id: symbol) => Selection): void {
    this.#store.select(include);
  }
}
