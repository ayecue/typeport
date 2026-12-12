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
  #refuses = false;

  /** `readLimit` returns the maximum record size from the first chunk, or `undefined` to refuse the record. */
  add(chunk: Uint8Array, isFinal: boolean, readLimit: (firstChunk: Uint8Array) => number | undefined): ChunkOutcome {
    if (this.#bytes === undefined && !this.#refuses) {
      const limit = readLimit(chunk);

      if (limit === undefined) this.#refuses = true;
      else this.#bytes = new Uint8Array(limit);
    }

    const bytes = this.#bytes;

    if (bytes === undefined || this.#length + chunk.byteLength > bytes.byteLength) {
      this.#bytes = undefined;
      this.#length = 0;
      this.#refuses = !isFinal;

      return REFUSAL;
    }

    bytes.set(chunk, this.#length);
    this.#length += chunk.byteLength;
    if (!isFinal) return INCOMPLETE;

    const record = bytes.subarray(0, this.#length);

    this.clear();

    return { kind: ChunkOutcomeKind.Complete, bytes: record };
  }

  clear(): void {
    this.#bytes = undefined;
    this.#length = 0;
    this.#refuses = false;
  }
}
