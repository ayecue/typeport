import { Sequence } from '../codec/sequence.js';

/** The last contiguous sequence. A POST response and a poll can contain the same records. */
export class Cursor {
  #sequence = 0n;

  get sequence(): bigint {
    return this.#sequence;
  }

  advance(sequence: bigint): boolean {
    if (this.#sequence === Sequence.MAX || sequence !== this.#sequence + 1n) return false;
    this.#sequence = sequence;

    return true;
  }
}
