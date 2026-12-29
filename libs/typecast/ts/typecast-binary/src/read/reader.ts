import {
  ASCII_LIMIT,
  BIGINT_ONE,
  BIGINT_WORD_BITS,
  BYTE_BITS,
  CONTINUATION,
  ERR_INVALID_BOOLEAN,
  ERR_INVALID_CHARACTER,
  ERR_INVALID_FLAGS,
  ERR_PROTO_KEY,
  ERR_TOO_LARGE,
  ERR_TRAILING_INPUT,
  ERR_UNEXPECTED_END,
  F32_BYTES,
  F64_BYTES,
  I16_MAX,
  I16_MIN,
  I32_MAX,
  I32_MIN,
  I8_SIGN_SHIFT,
  LITTLE_ENDIAN,
  MAX_CODE_POINT,
  NEWEST_MINOR,
  PROTO_KEY,
  SHORT_STRING_READ_LIMIT,
  LATIN1_STRING_READ_LIMIT,
  TINY_STRING_READ_LIMIT,
  SURROGATE_END,
  SURROGATE_START,
  TRUE_BYTE,
  U16_BYTES,
  U16_MAX,
  U32_BYTES,
  U32_MAX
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

const MIN_CANONICAL_NUM = [0, 128, 16_384, 2_097_152, 268_435_456] as const;
const MIN_CANONICAL_BIG = [
  0n,
  1n << 7n,
  1n << 14n,
  1n << 21n,
  1n << 28n,
  1n << 35n,
  1n << 42n,
  1n << 49n,
  1n << 56n
] as const;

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
    const first = bytes[offset];

    if (first === undefined) return undefined;

    const tail = Math.clz32(~first & 0xff) - 24;

    if (tail > 4) return undefined;

    const end = offset + 1 + tail;

    if (end > bytes.length) return undefined;
    if (tail === 4) {
      const value =
        (first & 0x07) +
        (bytes[offset + 1]! +
          bytes[offset + 2]! * 0x100 +
          bytes[offset + 3]! * 0x10000 +
          bytes[offset + 4]! * 0x1000000) *
          8;

      if (value < MIN_CANONICAL_NUM[4] || value > U32_MAX) return undefined;
    }

    return end;
  }

  getRemainderReader(): BinaryReader {
    const remainder = new BinaryReader(this.buffer, this.offset, this.end);

    remainder.minor = this.minor;

    return remainder;
  }

  get unreadLength(): number {
    return this.end - this.offset;
  }

  ensureUnread(length: number): void {
    if (this.offset + length > this.end) throw new RangeError(ERR_UNEXPECTED_END);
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
    return this.readFlagsChecked(mask, 0);
  }

  readFlagsChecked(mask: number, canonicalPairs: number): number {
    const flags = this.readByte();

    if ((flags & ~mask) !== 0 || ((flags >>> 1) & ~flags & canonicalPairs) !== 0)
      throw new RangeError(ERR_INVALID_FLAGS);

    return flags;
  }

  readBool(): boolean {
    const value = this.readByte();

    if (value > TRUE_BYTE) throw new RangeError(ERR_INVALID_BOOLEAN);

    return value === TRUE_BYTE;
  }

  readBoolList(count: number): boolean[] {
    const byteLen = (count + 7) >>> 3;
    const start = this.offset;

    this.skip(byteLen);

    const rem = count & 7;
    const buffer = this.buffer;

    if (rem !== 0 && buffer[start + byteLen - 1]! >>> rem !== 0) throw new RangeError(ERR_INVALID_BOOLEAN);

    const items = new Array<boolean>(count);
    const full = count >>> 3;
    let out = 0;

    for (let index = 0; index < full; index++) {
      const byte = buffer[start + index]!;

      items[out++] = (byte & 1) !== 0;
      items[out++] = (byte & 2) !== 0;
      items[out++] = (byte & 4) !== 0;
      items[out++] = (byte & 8) !== 0;
      items[out++] = (byte & 16) !== 0;
      items[out++] = (byte & 32) !== 0;
      items[out++] = (byte & 64) !== 0;
      items[out++] = (byte & 128) !== 0;
    }

    if (rem !== 0) {
      const last = buffer[start + full]!;

      for (let bit = 0; bit < rem; bit++) items[out++] = (last & (1 << bit)) !== 0;
    }

    return items;
  }

  readNullableBoolList(count: number): (boolean | null)[] {
    const byteLen = (count + 3) >>> 2;
    const start = this.offset;

    this.skip(byteLen);

    const rem = count & 3;
    const buffer = this.buffer;

    if (rem !== 0 && buffer[start + byteLen - 1]! >>> (rem * 2) !== 0) throw new RangeError(ERR_INVALID_BOOLEAN);

    for (let index = 0; index < byteLen; index++) {
      const byte = buffer[start + index]!;

      if ((byte & 0x55 & ~(byte >>> 1)) !== 0) throw new RangeError(ERR_INVALID_BOOLEAN);
    }

    const items = new Array<boolean | null>(count);

    for (let index = 0; index < count; index++) {
      const code = (buffer[start + (index >>> 2)]! >>> ((index & 3) * 2)) & 3;

      items[index] = code === 0 ? null : code === 3;
    }

    return items;
  }

  readPresenceBits(count: number): Uint8Array {
    const byteLen = (count + 7) >>> 3;
    const start = this.offset;

    this.skip(byteLen);

    const rem = count & 7;

    if (rem !== 0 && this.buffer[start + byteLen - 1]! >>> rem !== 0) throw new RangeError(ERR_INVALID_FLAGS);

    return this.buffer.subarray(start, start + byteLen);
  }

  readU8List(count: number): number[] {
    const start = this.offset;

    this.skip(count);

    const buffer = this.buffer;
    const items = new Array<number>(count);

    for (let index = 0; index < count; index++) items[index] = buffer[start + index]!;

    return items;
  }

  readI8List(count: number): number[] {
    const start = this.offset;

    this.skip(count);

    const buffer = this.buffer;
    const items = new Array<number>(count);

    for (let index = 0; index < count; index++) {
      items[index] = (buffer[start + index]! << I8_SIGN_SHIFT) >> I8_SIGN_SHIFT;
    }

    return items;
  }

  readF32List(count: number): number[] {
    const byteLen = count * F32_BYTES;
    const start = this.offset;

    this.skip(byteLen);

    const view = this.getDataView();
    const items = new Array<number>(count);

    for (let index = 0; index < count; index++) {
      items[index] = view.getFloat32(start + index * F32_BYTES, LITTLE_ENDIAN);
    }

    return items;
  }

  readF64List(count: number): number[] {
    const byteLen = count * F64_BYTES;
    const start = this.offset;

    this.skip(byteLen);

    const view = this.getDataView();
    const items = new Array<number>(count);

    for (let index = 0; index < count; index++) {
      items[index] = view.getFloat64(start + index * F64_BYTES, LITTLE_ENDIAN);
    }

    return items;
  }

  readFixed32List(count: number): number[] {
    const byteLen = count * U32_BYTES;
    const start = this.offset;

    this.skip(byteLen);

    const bytes = this.buffer;
    const items = new Array<number>(count);

    for (let index = 0; index < count; index++) {
      const pos = start + index * U32_BYTES;

      items[index] = (bytes[pos]! | (bytes[pos + 1]! << 8) | (bytes[pos + 2]! << 16) | (bytes[pos + 3]! << 24)) >>> 0;
    }

    return items;
  }

  readFixed64List(count: number): bigint[] {
    const byteLen = count * 8;
    const start = this.offset;

    this.skip(byteLen);

    const view = this.getDataView();
    const items = new Array<bigint>(count);

    for (let index = 0; index < count; index++) {
      items[index] = view.getBigUint64(start + index * 8, LITTLE_ENDIAN);
    }

    return items;
  }

  readVaruint(): number {
    const buffer = this.buffer;
    const end = this.end;
    const offset = this.offset;

    if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

    const first = buffer[offset]!;

    if ((first & CONTINUATION) === 0) {
      this.offset = offset + 1;

      return first;
    }

    if (first < 0xc0) {
      if (offset + 2 > end) throw new RangeError(ERR_UNEXPECTED_END);

      const value = (first & 0x3f) | (buffer[offset + 1]! << 6);

      if (value < 128) throw new RangeError(ERR_TOO_LARGE);
      this.offset = offset + 2;

      return value;
    }

    const tail = Math.clz32(~first & 0xff) - 24;

    if (tail > 4) throw new RangeError(ERR_TOO_LARGE);

    const next = offset + 1 + tail;

    if (next > end) throw new RangeError(ERR_UNEXPECTED_END);

    let value: number;

    if (tail === 2) {
      value = (first & 0x1f) | ((buffer[offset + 1]! | (buffer[offset + 2]! << 8)) << 5);
    } else if (tail === 3) {
      value = (first & 0x0f) | ((buffer[offset + 1]! | (buffer[offset + 2]! << 8) | (buffer[offset + 3]! << 16)) << 4);
    } else {
      value =
        (first & 0x07) +
        (buffer[offset + 1]! +
          buffer[offset + 2]! * 0x100 +
          buffer[offset + 3]! * 0x10000 +
          buffer[offset + 4]! * 0x1000000) *
          8;
    }

    if (value < MIN_CANONICAL_NUM[tail]! || value > U32_MAX) throw new RangeError(ERR_TOO_LARGE);
    this.offset = next;

    return value;
  }

  readVaruint64(): bigint {
    const buffer = this.buffer;
    const end = this.end;
    const offset = this.offset;

    if (offset >= end) throw new RangeError(ERR_UNEXPECTED_END);

    const first = buffer[offset]!;

    if ((first & CONTINUATION) === 0) {
      this.offset = offset + 1;

      return BigInt(first);
    }

    const tail = Math.clz32(~first & 0xff) - 24;
    const next = offset + 1 + tail;

    if (next > end) throw new RangeError(ERR_UNEXPECTED_END);

    let value: bigint;

    if (tail === 8) {
      value = this.getDataView().getBigUint64(offset + 1, LITTLE_ENDIAN);
    } else if (tail === 7) {
      const low =
        (buffer[offset + 1]! |
          (buffer[offset + 2]! << 8) |
          (buffer[offset + 3]! << 16) |
          (buffer[offset + 4]! << 24)) >>>
        0;
      const high = buffer[offset + 5]! | (buffer[offset + 6]! << 8) | (buffer[offset + 7]! << 16);

      value = BigInt(low) | (BigInt(high) << BIGINT_WORD_BITS);
    } else {
      const payloadBits = 7 - tail;
      let rest = 0n;

      for (let index = tail; index >= 1; index--) {
        rest = (rest << 8n) | BigInt(buffer[offset + index]!);
      }

      value = BigInt(first & ((1 << payloadBits) - 1)) | (rest << BigInt(payloadBits));
    }

    if (value < MIN_CANONICAL_BIG[tail]!) throw new RangeError(ERR_TOO_LARGE);
    this.offset = next;

    return value;
  }

  readVarint(): number {
    const zigzag = this.readVaruint();

    return zigzag % 2 === 0 ? zigzag / 2 : -(zigzag + 1) / 2;
  }

  readLength(): number {
    return this.readVaruint();
  }

  readUtf16LeWithUnits(units: number): string {
    const byteLength = units * 2;
    const start = this.offset;

    this.skip(byteLength);

    if (ucs2Slice !== undefined && isWellFormed !== undefined) {
      const text = ucs2Slice.call(this.buffer, start, this.offset);

      if (!isWellFormed.call(text)) throw new TypeError('invalid UTF-16LE surrogate');

      return text;
    }

    return utf16LeDecoder.decode(this.buffer.subarray(start, this.offset));
  }

  readUtf16Le(): string {
    return this.readUtf16LeWithUnits(this.readLength());
  }

  readValidatedUtf16Le(min: number, max: number, pattern?: Pattern): string {
    return this.readValidatedUtf16LeWithUnits(this.readLength(), min, max, pattern);
  }

  readValidatedUtf16LeWithUnits(units: number, min: number, max: number, pattern?: Pattern): string {
    const value = this.readUtf16LeWithUnits(units);

    if (this.validates) FieldValidation.validateText(this.path, value, min, max, pattern);

    return value;
  }

  readStringWithLength(length: number): string {
    const start = this.offset;

    this.skip(length);

    return BinaryReader.decodeUtf8(this.buffer, start, this.offset);
  }

  readString(): string {
    return this.readStringWithLength(this.readLength());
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

  validateLength(length: number, min: number, max: number): number {
    if (this.validates) FieldValidation.validateLength(this.path, length, min, max);

    return length;
  }

  readValidatedStringWithLength(length: number, min: number, max: number, pattern?: Pattern): string {
    if (!this.validates) return this.readStringWithLength(length);

    FieldValidation.validateLength(this.path, length, min, max);

    const start = this.offset;

    this.skip(length);
    FieldValidation.validatePattern(this.path, pattern, this.buffer, start, this.offset);

    return BinaryReader.decodeUtf8(this.buffer, start, this.offset);
  }

  readValidatedString(min: number, max: number, pattern?: Pattern): string {
    return this.readValidatedStringWithLength(this.readLength(), min, max, pattern);
  }

  readValidatedBytesWithLength(length: number, min: number, max: number): Uint8Array {
    if (this.validates) FieldValidation.validateLength(this.path, length, min, max);

    return this.readBytesWithLength(length);
  }

  readValidatedBytes(min: number, max: number): Uint8Array {
    return this.readValidatedBytesWithLength(this.readLength(), min, max);
  }

  validateRange<T extends number | bigint>(value: T, min: number | bigint, max: number | bigint): T {
    return this.validates ? FieldValidation.validateRange(this.path, value, min, max) : value;
  }

  readBytesWithLength(length: number): Uint8Array {
    const start = this.offset;

    this.skip(length);

    return this.buffer.slice(start, this.offset);
  }

  readBytes(): Uint8Array {
    return this.readBytesWithLength(this.readLength());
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

  readFixed16(): number {
    const start = this.offset;
    const end = start + U16_BYTES;

    if (end > this.end) throw new RangeError(ERR_UNEXPECTED_END);
    this.offset = end;

    return this.buffer[start]! | (this.buffer[start + 1]! << BYTE_BITS);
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
