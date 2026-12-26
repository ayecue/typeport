import type { PendingUpdate } from '../policy.js';
import type { Binding } from './binding.js';

export class Slot {
  eligible = false;

  constructor(
    readonly binding: Binding,
    readonly key: number,
    public handle: symbol,
    public bytes: number,
    public expires: number
  ) {}

  describe(): PendingUpdate {
    return { handle: this.handle, bytes: this.bytes, eligible: this.eligible };
  }

  replace(handle: symbol, bytes: number, expires: number): void {
    this.handle = handle;
    this.bytes = bytes;
    this.expires = expires;
  }
}
