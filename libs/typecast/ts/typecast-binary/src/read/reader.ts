import {
  ASCII_LIMIT,
  BIGINT_ONE,
  BIGINT_SHIFT,
  BIGINT_WORD_BITS,
  BYTE_BITS,
  CONTINUATION,
  LAST_U32_PAYLOAD,
  MAX_U32_BYTES,
  ERR_INVALID_BOOLEAN,
  ERR_INVALID_CHARACTER,
  ERR_INVALID_FLAGS,
  ERR_PROTO_KEY,
  ERR_TOO_LARGE,
  ERR_TRAILING_INPUT,
  ERR_UNEXPECTED_END,
  SAFE_VARUINT_BYTES,
  F32_BYTES,
  F64_BYTES,
  I16_MAX,
  I16_MIN,
  I32_MAX,
  I32_MIN,
  I8_SIGN_SHIFT,
  LITTLE_ENDIAN,
  MAX_CODE_POINT,
  MAX_U64_BYTES,
  NEWEST_MINOR,
  PAYLOAD,
  PROTO_KEY,
  SHIFT,
  SHORT_STRING_READ_LIMIT,
  LATIN1_STRING_READ_LIMIT,
  TINY_STRING_READ_LIMIT,
  SHIFT_VARUINT_BYTES,
  SURROGATE_END,
  SURROGATE_START,
  TRUE_BYTE,
  U16_MAX,
  U32_BYTES,
  U32_MAX,
  U64_MAX
} from '../encoding/const.js';

import { FieldValidation } from '../values/validation.js';
import type { Pattern } from '@typeport/typedef-core';
import { ImportMinorMapping } from '@typeport/typecast-core';

const utf8Decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const utf16LeDecoder = new TextDecoder('utf-16le', { fatal: true, ignoreBOM: true });

const NodeBuffer = (globalThis as { Buffer?: { prototype: { latin1Slice?: unknown; ucs2Slice?: unknown } } }).Buffer;
const latin1Slice = NodeBuffer?.prototype.latin1Slice as
  ((this: Uint8Array, start: number, end: number) => string) | undefined;
const ucs2Slice = NodeBuffer?.prototype.ucs2Slice as
  ((this: Uint8Array, start: number, end: number) => string) | undefined;
const isWellFormed = (String.prototype as { isWellFormed?: (this: string) => boolean }).isWellFormed;

export class BinaryReader {
  static readonly NEWEST_MINOR = NEWEST_MINOR;
  minor = NEWEST_MINOR;
  validates = false;
  private path: number[] | undefined;
  private dataView: DataView | undefined;
  offset: number;
  end: number;

  constructor(
    readonly buffer: Uint8Array,
    start = 0,
    end = buffer.length
  ) {
    this.offset = start;
    this.end = end;
  }

  enterImportMinor(minors: readonly number[]): number {
    const importerMinor = this.minor;

    this.minor = ImportMinorMapping.resolve(minors, importerMinor);

    return importerMinor;
  }

  static findVaruintEnd(bytes: Uint8Array, offset: number): number | undefined {
    for (let index = 0; index < MAX_U32_BYTES; index++) {
      const byte = bytes[offset + index];

      if (byte === undefined) return undefined;

      if ((byte & CONTINUATION) !== 0) continue;

      return index === MAX_U32_BYTES - 1 && byte > LAST_U32_PAYLOAD ? undefined : offset + index + 1;
    }

    return undefined;
  }

  getRemainderReader(): BinaryReader {
    const remainder = new BinaryReader(this.buffer, this.offset, this.end);

    remainder.minor = this.minor;

    return remainder;
  }

  get unreadLength(): number {
    return this.end - this.offset;
  }

  verifyEnd(): void {
    if (this.offset !== this.end) throw new RangeError(ERR_TRAILING_INPUT);
  }

  skip(length: number): void {
    const end = this.offset + length;

    if (!Number.isSafeInteger(length) || length < 0 || end > this.end) throw new RangeError(ERR_UNEXPECTED_END);
    this.offset = end;
  }

  readByte(): number {
    if (this.offset >= this.end) throw new RangeError(ERR_UNEXPECTED_END);

    return this.buffer[this.offset++]!;
  }

  readFlags(mask: number): number {
    const flags = this.readByte();

    if ((flags & ~mask) !== 0) throw new RangeError(ERR_INVALID_FLAGS);

    return flags;
  }

  readBool(): boolean {
    const value = this.readByte();

    if (value > TRUE_BYTE) throw new RangeError(ERR_INVALID_BOOLEAN);

    return value === TRUE_BYTE;
  }

  readVaruint(): number {
    const buffer = this.buffer;
    const end = this.end;
    let offset = this.offset;

    if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

    const first = buffer[offset++]!;

    if ((first & CONTINUATION) === 0) {
      this.offset = offset;

      return first;
    }

    let value = first & PAYLOAD;

    for (let shift = SHIFT; shift < SHIFT_VARUINT_BYTES * SHIFT; shift += SHIFT) {
      if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

      const byte = buffer[offset++]!;

      value |= (byte & PAYLOAD) << shift;
      if ((byte & CONTINUATION) !== 0) continue;
      this.offset = offset;

      return value >>> 0;
    }

    if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

    const lastByte = buffer[offset++]!;

    if (lastByte > U32_MAX >>> (SHIFT_VARUINT_BYTES * SHIFT)) throw new RangeError(ERR_TOO_LARGE);
    this.offset = offset;

    return (value >>> 0) + lastByte * 2 ** (SHIFT_VARUINT_BYTES * SHIFT);
  }

  readVaruint64(): bigint {
    const buffer = this.buffer;
    const end = this.end;
    let offset = this.offset;

    if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

    const first = buffer[offset++]!;

    if ((first & CONTINUATION) === 0) {
      this.offset = offset;

      return BigInt(first);
    }

    let value = first & PAYLOAD;
    let scale = CONTINUATION;

    for (let index = 1; index < SAFE_VARUINT_BYTES; index++) {
      if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

      const byte = buffer[offset++]!;

      value += (byte & PAYLOAD) * scale;
      if ((byte & CONTINUATION) === 0) {
        this.offset = offset;

        return BigInt(value);
      }

      scale *= CONTINUATION;
    }

    this.offset = offset;

    const value64 = this.continueVaruint64(BigInt(value), BigInt(SAFE_VARUINT_BYTES) * BIGINT_SHIFT);

    if (value64 > U64_MAX) throw new RangeError(ERR_TOO_LARGE);

    return value64;
  }

  readVarint(): number {
    const zigzag = this.readVaruint();

    return zigzag % 2 === 0 ? zigzag / 2 : -(zigzag + 1) / 2;
  }

  private continueVaruint64(value: bigint, shift: bigint): bigint {
    for (let index = Number(shift / BIGINT_SHIFT); index < MAX_U64_BYTES; index++) {
      const byte = this.readByte();

      value |= BigInt(byte & PAYLOAD) << shift;
      if ((byte & CONTINUATION) === 0) return value;
      shift += BIGINT_SHIFT;
    }

    throw new RangeError(ERR_TOO_LARGE);
  }

  readLength(): number {
    return this.readVaruint();
  }

  readUtf16Le(): string {
    const length = this.readLength();
    const start = this.offset;

    this.skip(length);

    if (ucs2Slice !== undefined && isWellFormed !== undefined) {
      if ((length & 1) !== 0) throw new TypeError('invalid UTF-16LE byte length');

      const text = ucs2Slice.call(this.buffer, start, this.offset);

      if (!isWellFormed.call(text)) throw new TypeError('invalid UTF-16LE surrogate');

      return text;
    }

    return utf16LeDecoder.decode(this.buffer.subarray(start, this.offset));
  }

  readValidatedUtf16Le(min: number, max: number, pattern?: Pattern): string {
    const value = this.readUtf16Le();

    if (this.validates) FieldValidation.validateText(this.path, value, min, max, pattern);

    return value;
  }

  readString(): string {
    const length = this.readLength();
    const start = this.offset;

    this.skip(length);

    return BinaryReader.decodeUtf8(this.buffer, start, this.offset);
  }

  enter(position: number): void {
    if (!this.validates) return;
    this.path = FieldValidation.enterField(this.path, position);
  }

  advance(): void {
    if (!this.validates) return;
    FieldValidation.advance(this.path);
  }

  exit(): void {
    if (!this.validates) return;
    this.path?.pop();
  }

  readValidatedLength(min: number, max: number): number {
    const length = this.readLength();

    if (this.validates) FieldValidation.validateLength(this.path, length, min, max);

    return length;
  }

  readValidatedString(min: number, max: number, pattern?: Pattern): string {
    if (!this.validates) return this.readString();

    const length = this.readLength();

    FieldValidation.validateLength(this.path, length, min, max);

    const start = this.offset;

    this.skip(length);
    FieldValidation.validatePattern(this.path, pattern, this.buffer, start, this.offset);

    return BinaryReader.decodeUtf8(this.buffer, start, this.offset);
  }

  readValidatedBytes(min: number, max: number): Uint8Array {
    if (!this.validates) return this.readBytes();

    const length = this.readLength();

    FieldValidation.validateLength(this.path, length, min, max);

    const start = this.offset;

    this.skip(length);

    return this.buffer.slice(start, this.offset);
  }

  validateRange<T extends number | bigint>(value: T, min: number | bigint, max: number | bigint): T {
    return this.validates ? FieldValidation.validateRange(this.path, value, min, max) : value;
  }

  readBytes(): Uint8Array {
    const length = this.readLength();
    const start = this.offset;

    this.skip(length);

    return this.buffer.slice(start, this.offset);
  }

  readChar(): string {
    const code = this.readVaruint();

    if (code > MAX_CODE_POINT || (code >= SURROGATE_START && code <= SURROGATE_END)) {
      throw new RangeError(ERR_INVALID_CHARACTER);
    }

    return String.fromCodePoint(code);
  }

  readU8(): number {
    return this.readByte();
  }

  readI8(): number {
    return (this.readByte() << I8_SIGN_SHIFT) >> I8_SIGN_SHIFT;
  }

  readU16(): number {
    return BinaryReader.requireRange(this.readVaruint(), 0, U16_MAX);
  }

  readU32(): number {
    return this.readVaruint();
  }

  readU64(): bigint {
    return this.readVaruint64();
  }

  readI16(): number {
    return BinaryReader.requireRange(this.readVarint(), I16_MIN, I16_MAX);
  }

  readI32(): number {
    return BinaryReader.requireRange(this.readVarint(), I32_MIN, I32_MAX);
  }

  readI64(): bigint {
    const buffer = this.buffer;
    const start = this.offset;
    let value = 0;
    let scale = 1;

    for (let index = start; index < this.end && index - start < SAFE_VARUINT_BYTES; index++) {
      const byte = buffer[index]!;

      value += (byte & PAYLOAD) * scale;
      if ((byte & CONTINUATION) === 0) {
        this.offset = index + 1;

        return BigInt(value % 2 === 0 ? value / 2 : -(value + 1) / 2);
      }

      scale *= CONTINUATION;
    }

    const zigzag = this.readVaruint64();

    return (zigzag & BIGINT_ONE) === 0n ? zigzag >> BIGINT_ONE : -((zigzag + BIGINT_ONE) >> BIGINT_ONE);
  }

  private getDataView(): DataView {
    return (this.dataView ??= new DataView(this.buffer.buffer, this.buffer.byteOffset, this.buffer.byteLength));
  }

  readF32(): number {
    const start = this.offset;
    const end = start + F32_BYTES;

    if (end > this.end) throw new RangeError(ERR_UNEXPECTED_END);
    this.offset = end;

    return this.getDataView().getFloat32(start, LITTLE_ENDIAN);
  }

  readF64(): number {
    const start = this.offset;
    const end = start + F64_BYTES;

    if (end > this.end) throw new RangeError(ERR_UNEXPECTED_END);
    this.offset = end;

    return this.getDataView().getFloat64(start, LITTLE_ENDIAN);
  }

  readFixed32(): number {
    const start = this.offset;
    const end = start + U32_BYTES;

    if (end > this.end) throw new RangeError(ERR_UNEXPECTED_END);
    this.offset = end;

    const bytes = this.buffer;

    return (
      (bytes[start]! |
        (bytes[start + 1]! << BYTE_BITS) |
        (bytes[start + 2]! << (2 * BYTE_BITS)) |
        (bytes[start + 3]! << (3 * BYTE_BITS))) >>>
      0
    );
  }

  readFixed64(): bigint {
    const low = this.readFixed32();
    const high = this.readFixed32();

    return (BigInt(high) << BIGINT_WORD_BITS) | BigInt(low);
  }

  static setObjectProperty<V>(obj: Record<string, V>, key: string, value: V): void {
    if (key === PROTO_KEY) throw new RangeError(ERR_PROTO_KEY);
    obj[key] = value;
  }

  private static requireRange(value: number, minimum: number, maximum: number): number {
    if (value < minimum || value > maximum) throw new RangeError(ERR_TOO_LARGE);

    return value;
  }

  private static decodeUtf8(bytes: Uint8Array, start: number, end: number): string {
    const length = end - start;

    if (latin1Slice !== undefined && length > TINY_STRING_READ_LIMIT && length <= LATIN1_STRING_READ_LIMIT) {
      for (let index = start; index < end; index++)
        if (bytes[index]! >= ASCII_LIMIT) return utf8Decoder.decode(bytes.subarray(start, end));

      return latin1Slice.call(bytes, start, end);
    }

    if (length > SHORT_STRING_READ_LIMIT) return utf8Decoder.decode(bytes.subarray(start, end));

    let text = '';

    for (let index = start; index < end; index++) {
      const byte = bytes[index]!;

      if (byte >= ASCII_LIMIT) return utf8Decoder.decode(bytes.subarray(start, end));
      text += String.fromCharCode(byte);
    }

    return text;
  }
}
