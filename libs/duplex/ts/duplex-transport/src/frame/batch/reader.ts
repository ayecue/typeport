import { BinaryReader } from '@typeport/typecast-binary';
import { CORE } from '@typeport/duplex-core';
import { SliceKey } from '../key.js';

export const ERR_NO_SLICES = 'a batch of no slices';

export interface Slice {
  readonly key: SliceKey;
  readonly start: number;
  readonly end: number;
}

export class BatchReader {
  readonly bytes: Uint8Array;
  readonly core: number;
  readonly #reader: BinaryReader;
  #remainingSlices: number;

  private constructor(bytes: Uint8Array) {
    this.bytes = bytes;

    const reader = new BinaryReader(bytes);

    this.core = reader.readU8();
    this.#remainingSlices = reader.readU32();
    if (this.#remainingSlices === 0) throw new RangeError(ERR_NO_SLICES);
    this.#reader = reader;
  }

  static parse(bytes: Uint8Array): BatchReader {
    return new BatchReader(bytes);
  }

  static read(data: unknown): BatchReader | undefined {
    const bytes = BatchReader.#convertToBytes(data);

    if (bytes === undefined) return undefined;
    try {
      return new BatchReader(bytes);
    } catch {
      return undefined;
    }
  }

  static #convertToBytes(data: unknown): Uint8Array | undefined {
    if (data instanceof Uint8Array) return data;
    if (data instanceof ArrayBuffer) return new Uint8Array(data);

    return undefined;
  }

  get isCurrentMajor(): boolean {
    return this.core === CORE.major;
  }

  get hasSlices(): boolean {
    return this.#remainingSlices !== 0;
  }

  readNext(): Slice | undefined {
    if (this.#remainingSlices === 0) return undefined;
    this.#remainingSlices--;

    const reader = this.#reader;
    const key = SliceKey.read(reader);
    const length = this.#remainingSlices === 0 ? reader.unreadLength : reader.readLength();
    const start = reader.offset;

    reader.skip(length);

    return { key, start, end: start + length };
  }
}
