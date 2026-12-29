import type { PendingUpdate } from '../policy.js';
import type { Binding } from './binding.js';

export class Slot {
  eligible = false;
  visiting = false;
  leaf = 0;

  constructor(
    readonly binding: Binding,
    readonly position: number,
    readonly key: number,
    public handle: symbol,
    public bytes: number,
    public expires: number
  ) {}

  visit<T>(callback: (handle: symbol) => T): T {
    this.visiting = true;
    try {
      return callback(this.handle);
    } finally {
      this.visiting = false;
    }
  }

  get deadline(): number {
    return Math.min(this.expires, this.binding.deadline);
  }

  describe(): PendingUpdate {
    return { handle: this.handle, bytes: this.bytes, eligible: this.eligible };
  }

  replace(handle: symbol, bytes: number, expires: number): void {
    this.handle = handle;
    this.bytes = bytes;
    this.expires = expires;
  }
}
