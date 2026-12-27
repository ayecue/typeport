import type { SlotOptions } from './options.js';

const DEFAULT_MAX_SLOTS = 1;
const DEFAULT_MAX_OWNERS = 64;
const REQUEST_INTERVALS = 2;

/** Shares a fixed number of batch slots in turn between owners, with at most one slot and one request for each. */
export class SlotPool {
  readonly maxSlots: number;
  readonly #maxOwners: number;
  readonly #clock: () => number;
  readonly #requestLifetimes = new Map<number, number>();
  /** Expiry times in waiting order. An owner that stopped ticking would otherwise reserve its turn forever. */
  readonly #requests = new Map<number, number>();
  readonly #slotOwners = new Map<number, number>();
  #nextOwnerId = 0;
  #nextSlotId = 0;

  constructor(options: SlotOptions) {
    this.maxSlots = SlotPool.#validateLimit('maxSlots', options.maxSlots ?? DEFAULT_MAX_SLOTS);
    this.#maxOwners = SlotPool.#validateLimit('maxOwners', options.maxOwners ?? DEFAULT_MAX_OWNERS);
    this.#clock = options.clock ?? (() => performance.now());
  }

  get reservedCount(): number {
    return this.#slotOwners.size;
  }

  registerOwner(intervalMs: number, previousOwnerId?: number): number | undefined {
    if (this.#requestLifetimes.size >= this.#maxOwners) return undefined;

    const ownerId = previousOwnerId ?? ++this.#nextOwnerId;

    this.#requestLifetimes.set(ownerId, intervalMs * REQUEST_INTERVALS);

    return ownerId;
  }

  unregisterOwner(ownerId: number): void {
    this.#requestLifetimes.delete(ownerId);
    this.#requests.delete(ownerId);
  }

  tryReserve(ownerId: number, isFinal: boolean): number | undefined {
    const requestLifetime = this.#requestLifetimes.get(ownerId);

    if (requestLifetime === undefined || this.#hasSlot(ownerId)) return undefined;

    const now = this.#clock();
    const unreservedSlots = this.maxSlots - this.#slotOwners.size;

    this.#removeExpiredRequests(now);
    if (unreservedSlots <= (isFinal ? 0 : this.#countEarlierRequests(ownerId))) {
      // Renewing a request retains its place.
      this.#requests.set(ownerId, now + requestLifetime);

      return undefined;
    }

    const slotId = ++this.#nextSlotId;

    this.#requests.delete(ownerId);
    this.#slotOwners.set(slotId, ownerId);

    return slotId;
  }

  release(slotId: number): void {
    this.#slotOwners.delete(slotId);
  }

  releaseAll(): void {
    this.#slotOwners.clear();
  }

  #hasSlot(ownerId: number): boolean {
    for (const slotOwner of this.#slotOwners.values()) if (slotOwner === ownerId) return true;

    return false;
  }

  #countEarlierRequests(ownerId: number): number {
    let count = 0;

    for (const queuedOwnerId of this.#requests.keys()) {
      if (queuedOwnerId === ownerId) break;
      count++;
    }

    return count;
  }

  #removeExpiredRequests(now: number): void {
    for (const [ownerId, expiry] of this.#requests) if (expiry <= now) this.#requests.delete(ownerId);
  }

  static #validateLimit(name: string, limit: number): number {
    if (!Number.isInteger(limit) || limit < 1) throw new RangeError(`${name} must be a positive integer`);

    return limit;
  }
}
