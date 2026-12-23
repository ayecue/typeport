import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import {
  ERR_FRAME_TRUNCATION,
  ERR_NO_SLICES,
  LAST_PIECE_FLAG,
  FRAGMENT_HEAD_BYTES,
  LAST_FRAME,
  NATIVE_BATCH_MIN_BYTES
} from '../const.js';
import { FrameKind } from '../definition.generated.js';
import { CORE } from '../protocol/index.js';
import { SliceKey } from './route.js';

type NodeBuffer = { concat(parts: Uint8Array[]): Uint8Array; poolSize: number };

const NodeBuffer = (globalThis as unknown as { Buffer?: NodeBuffer }).Buffer;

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

export class BatchWriter {
  #writer: BinaryWriter;
  #remainingSlices: number;
  #nodeBuffer: NodeBuffer | undefined;
  #batch: Uint8Array | undefined;

  constructor(writer: BinaryWriter, core: number, slices: number) {
    if (slices === 0) throw new RangeError(ERR_NO_SLICES);
    writer.reset();
    writer.writeU8(core);
    writer.writeU32(slices);
    this.#writer = writer;
    this.#remainingSlices = slices;
  }

  finish(): Uint8Array {
    if (this.#remainingSlices !== 0) throw new RangeError(ERR_FRAME_TRUNCATION);

    return this.#batch ?? this.#writer.getBytes();
  }

  #beginSlice(key: SliceKey, length: number, payloadLength: number): BinaryWriter {
    this.#remainingSlices--;
    SliceKey.write(this.#writer, key);
    if (this.#remainingSlices > 0) {
      this.#writer.writeLength(length);
    } else if (
      payloadLength >= NATIVE_BATCH_MIN_BYTES &&
      typeof NodeBuffer?.concat === 'function' &&
      payloadLength >= NodeBuffer.poolSize / 2
    ) {
      this.#nodeBuffer = NodeBuffer;
    } else {
      this.#writer = BinaryWriter.fromPrefix(this.#writer, length);
    }

    return this.#writer;
  }

  #writePayload(bytes: Uint8Array, start: number, end: number): void {
    if (this.#nodeBuffer === undefined) return this.#writer.writeRawRange(bytes, start, end);

    // Node fills the allocation directly. A driver may transfer the entire
    // ArrayBuffer, so copy any view into a larger pool before transferring it.
    const batch = this.#nodeBuffer.concat([this.#writer.getBytes(), bytes.subarray(start, end)]);

    this.#batch = batch.buffer.byteLength === batch.length ? new Uint8Array(batch.buffer) : Uint8Array.from(batch);
  }

  writeSlice(key: SliceKey, bytes: Uint8Array, start: number, end: number, lastFrameStart: number): void {
    const lastBodyStart = BinaryReader.findVaruintEnd(bytes, lastFrameStart + 1);

    if (lastBodyStart === undefined || lastBodyStart > end) throw new RangeError(ERR_FRAME_TRUNCATION);

    // With multiple frames, write both ranges directly into the destination
    // to avoid copying earlier frames through the prefix buffer.
    const bodyLength = end - lastBodyStart;
    const writer = this.#beginSlice(
      key,
      lastFrameStart - start + 1 + bodyLength,
      lastFrameStart === start ? bodyLength : 0
    );

    writer.writeRawRange(bytes, start, lastFrameStart);
    writer.writeByte(bytes[lastFrameStart]! | LAST_FRAME);
    this.#writePayload(bytes, lastBodyStart, end);
  }

  writeFragment(key: SliceKey, bytes: Uint8Array, start: number, end: number, isLastPiece: boolean): void {
    const writer = this.#beginSlice(key, FRAGMENT_HEAD_BYTES + end - start, end - start);

    writer.writeByte(FrameKind.Fragment | LAST_FRAME);
    writer.writeByte(isLastPiece ? LAST_PIECE_FLAG : 0);
    this.#writePayload(bytes, start, end);
  }

  writeLastSlice(key: SliceKey, frames: Uint8Array): void {
    this.#beginSlice(key, frames.length, frames.length);
    this.#writePayload(frames, 0, frames.length);
  }
}
