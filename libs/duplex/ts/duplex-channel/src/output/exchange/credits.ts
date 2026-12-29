import { CreditFrame } from './credit.js';

const INITIAL_CAPACITY = 16;
const EMPTY_KEY = -1;
const DELETED_KEY = -2;

// Open-addressed hash table + circular ring buffer retains high-water capacity across drains while staying bounded
// under sustained turnover (wrapping around without growing when live count stays small).
export class CreditQueue {
  #keys = new Float64Array(INITIAL_CAPACITY).fill(EMPTY_KEY);
  #indices = new Int32Array(INITIAL_CAPACITY);
  #ring: (CreditFrame | undefined)[] = new Array<CreditFrame | undefined>(INITIAL_CAPACITY);
  #head = 0;
  #tail = 0;
  #ringCount = 0;
  #size = 0;
  #occupied = 0;

  get size(): number {
    return this.#size;
  }

  get capacity(): number {
    return this.#ring.length;
  }

  add(frame: CreditFrame): void {
    const { exchangeId, kind, count, lifetime } = frame;
    const slot = this.#findSlot(exchangeId);

    if (slot >= 0) {
      const index = this.#indices[slot]!;
      const existing = this.#ring[index]!;

      this.#ring[index] =
        existing.lifetime === lifetime ? new CreditFrame(kind, exchangeId, existing.count + count, lifetime) : frame;

      return;
    }

    if ((this.#occupied + 1) * 4 >= this.#keys.length * 3) {
      const target = this.#size * 2 >= this.#keys.length ? this.#keys.length * 2 : this.#keys.length;

      this.#rehash(target);
    }

    if (this.#ringCount === this.#ring.length) {
      const target = this.#size * 2 >= this.#ring.length ? this.#ring.length * 2 : this.#ring.length;

      this.#compactRing(target);
    }

    const index = this.#tail;

    this.#ring[index] = frame;
    this.#tail = (index + 1) & (this.#ring.length - 1);
    this.#ringCount++;
    this.#insert(exchangeId, index);
    this.#size++;
  }

  discard(exchangeId: number): void {
    const slot = this.#findSlot(exchangeId);

    if (slot < 0) return;

    const index = this.#indices[slot]!;

    this.#ring[index] = undefined;
    this.#keys[slot] = DELETED_KEY;
    this.#size--;
    if (this.#size !== 0) return;
    this.#resetEmpty();
  }

  shift(): CreditFrame | undefined {
    if (this.#size === 0) return undefined;

    const ring = this.#ring;
    const mask = ring.length - 1;
    let head = this.#head;
    let count = this.#ringCount;

    while (count > 0) {
      const frame = ring[head];

      ring[head] = undefined;
      head = (head + 1) & mask;
      count--;
      if (frame === undefined) continue;
      this.#head = head;
      this.#ringCount = count;

      const slot = this.#findSlot(frame.exchangeId);

      if (slot >= 0) this.#keys[slot] = DELETED_KEY;
      this.#size--;
      if (this.#size === 0) this.#resetEmpty();

      return frame;
    }

    this.#resetEmpty();

    return undefined;
  }

  clear(): void {
    const ring = this.#ring;
    const mask = ring.length - 1;
    let head = this.#head;

    for (let count = 0; count < this.#ringCount; count++) {
      ring[head] = undefined;
      head = (head + 1) & mask;
    }

    this.#size = 0;
    this.#resetEmpty();
  }

  #resetEmpty(): void {
    this.#head = 0;
    this.#tail = 0;
    this.#ringCount = 0;
    if (this.#occupied === 0) return;
    this.#keys.fill(EMPTY_KEY);
    this.#occupied = 0;
  }

  #compactRing(newCapacity: number): void {
    const oldRing = this.#ring;
    const oldMask = oldRing.length - 1;
    const nextRing = newCapacity === oldRing.length ? oldRing : new Array<CreditFrame | undefined>(newCapacity);
    const live: CreditFrame[] = new Array<CreditFrame>(this.#size);
    let head = this.#head;
    let liveCount = 0;

    for (let count = 0; count < this.#ringCount; count++) {
      const frame = oldRing[head];

      oldRing[head] = undefined;
      head = (head + 1) & oldMask;
      if (frame === undefined) continue;
      live[liveCount++] = frame;
    }

    for (let index = 0; index < liveCount; index++) {
      const frame = live[index]!;

      nextRing[index] = frame;

      const slot = this.#findSlot(frame.exchangeId);

      if (slot < 0) continue;
      this.#indices[slot] = index;
    }

    this.#ring = nextRing;
    this.#head = 0;
    this.#tail = liveCount & (newCapacity - 1);
    this.#ringCount = liveCount;
  }

  #findSlot(exchangeId: number): number {
    const keys = this.#keys;
    const mask = keys.length - 1;
    let slot = (Math.imul(exchangeId, 2654435761) >>> 0) & mask;

    for (;;) {
      const key = keys[slot]!;

      if (key === exchangeId) return slot;
      if (key === EMPTY_KEY) return -1;
      slot = (slot + 1) & mask;
    }
  }

  #insert(exchangeId: number, index: number): void {
    const keys = this.#keys;
    const mask = keys.length - 1;
    let slot = (Math.imul(exchangeId, 2654435761) >>> 0) & mask;

    for (;;) {
      const key = keys[slot]!;

      if (key === EMPTY_KEY) {
        keys[slot] = exchangeId;
        this.#indices[slot] = index;
        this.#occupied++;

        return;
      }

      if (key === DELETED_KEY) {
        keys[slot] = exchangeId;
        this.#indices[slot] = index;

        return;
      }

      slot = (slot + 1) & mask;
    }
  }

  #rehash(newCapacity: number): void {
    const oldKeys = this.#keys;
    const oldIndices = this.#indices;
    const newKeys = new Float64Array(newCapacity).fill(EMPTY_KEY);
    const newIndices = new Int32Array(newCapacity);
    const mask = newCapacity - 1;
    let occupied = 0;

    for (let i = 0; i < oldKeys.length; i++) {
      const key = oldKeys[i]!;

      if (key < 0) continue;

      let slot = (Math.imul(key, 2654435761) >>> 0) & mask;

      while (newKeys[slot] !== EMPTY_KEY) slot = (slot + 1) & mask;
      newKeys[slot] = key;
      newIndices[slot] = oldIndices[i]!;
      occupied++;
    }

    this.#keys = newKeys;
    this.#indices = newIndices;
    this.#occupied = occupied;
  }
}
