export enum ChunkOutcomeKind {
  Incomplete,
  Complete,
  /** The record's chunks through its final chunk are discarded. */
  Refusal
}

export type ChunkOutcome =
  | { readonly kind: ChunkOutcomeKind.Incomplete }
  | { readonly kind: ChunkOutcomeKind.Complete; readonly bytes: Uint8Array }
  | { readonly kind: ChunkOutcomeKind.Refusal };

const INCOMPLETE: ChunkOutcome = { kind: ChunkOutcomeKind.Incomplete };
const REFUSAL: ChunkOutcome = { kind: ChunkOutcomeKind.Refusal };

export class ChunkAssembler {
  #bytes: Uint8Array | undefined;
  #length = 0;
  #limit: number | undefined;
  #refuses = false;

  /** `readLimit` returns the maximum record size from the first chunk, or `undefined` to refuse the record. */
  add(chunk: Uint8Array, isFinal: boolean, readLimit: (firstChunk: Uint8Array) => number | undefined): ChunkOutcome {
    if (this.#limit === undefined && !this.#refuses) this.#limit = readLimit(chunk);

    const limit = this.#limit;
    const length = this.#length + chunk.byteLength;

    if (limit === undefined || !Number.isSafeInteger(limit) || length > limit) {
      this.clear();
      this.#refuses = !isFinal;

      return REFUSAL;
    }

    const bytes = this.#reserveCapacity(length, limit, isFinal);

    bytes.set(chunk, this.#length);
    this.#length = length;
    if (!isFinal) return INCOMPLETE;

    const record = bytes.subarray(0, this.#length);

    this.clear();

    return { kind: ChunkOutcomeKind.Complete, bytes: record };
  }

  /**
   * Keeps the capacity within twice the received bytes, because a first chunk can announce any limit. Doubling keeps
   * the copies of tiny chunks linear. Once half the limit has arrived, one allocation covers the remainder.
   */
  #reserveCapacity(requiredLength: number, limit: number, isFinal: boolean): Uint8Array {
    const current = this.#bytes;

    if (current !== undefined && requiredLength <= current.byteLength) return current;

    let capacity = requiredLength;

    if (!isFinal) {
      capacity =
        limit - requiredLength <= requiredLength ? limit : Math.max(requiredLength, (current?.byteLength ?? 0) * 2);
    }

    const bytes = new Uint8Array(capacity);

    if (current !== undefined) bytes.set(current.subarray(0, this.#length));
    this.#bytes = bytes;

    return bytes;
  }

  clear(): void {
    this.#bytes = undefined;
    this.#length = 0;
    this.#limit = undefined;
    this.#refuses = false;
  }
}
