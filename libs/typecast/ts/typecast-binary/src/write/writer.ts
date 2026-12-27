import { FieldValidation } from '../values/validation.js';
import type { Pattern } from '@typeport/typedef-core';
import { ImportMinorMapping } from '@typeport/typecast-core';
import {
  ASCII_LIMIT,
  BIGINT_ONE,
  BIGINT_WORD_BITS,
  BMP_END,
  BYTE_BITS,
  BYTE_RANGE,
  CONTINUATION,
  ERR_CHARACTER,
  ERR_LONE_SURROGATE,
  F32_BYTES,
  F64_BYTES,
  FALSE_BYTE,
  GROWTH_FACTOR,
  I16_MAX,
  I16_MIN,
  I32_MAX,
  I32_MIN,
  I64_MAX,
  I64_MIN,
  ZIGZAG_SAFE_LIMIT,
  I8_MAX,
  I8_MIN,
  LITTLE_ENDIAN,
  LONE_SURROGATE,
  MAX_CODE_POINT,
  MAX_U32_BYTES,
  MAX_U64_BYTES,
  MAX_UTF8_BYTES_PER_UNIT,
  NEWEST_MINOR,
  PAYLOAD,
  SHIFT,
  LOOP_COPY_LIMIT,
  SHORT_STRING_WRITE_LIMIT,
  SHORT_STRING_WRITE_LIMIT_UTF8,
  SURROGATE_END,
  SURROGATE_START,
  TRUE_BYTE,
  U16_MAX,
  U32_BYTES,
  U32_MASK,
  U32_MAX,
  U32_RANGE,
  U64_MAX,
  U8_MAX,
  WRITER_CAPACITY,
  ZIGZAG_SHIFT
} from '../encoding/const.js';

const encoder = new TextEncoder();
const isWellFormed = (String.prototype as { isWellFormed?: (this: string) => boolean }).isWellFormed;

const NodeBuffer = (
  globalThis as {
    Buffer?: {
      prototype: { utf8Write?: unknown };
      from(
        buffer: ArrayBufferLike,
        offset: number,
        length: number
      ): { write(text: string, encoding: 'utf16le'): number };
    };
  }
).Buffer;
const utf8Write = NodeBuffer?.prototype.utf8Write as
  ((this: Uint8Array, value: string, offset: number, length: number) => number) | undefined;
const shortStringLimit = utf8Write === undefined ? SHORT_STRING_WRITE_LIMIT : SHORT_STRING_WRITE_LIMIT_UTF8;

const CAPACITY_OVERFLOW = Symbol('capacityExceeded');

export class BinaryWriter {
  static readonly NEWEST_MINOR = NEWEST_MINOR;
  /** Largest range that writeRawRange copies without creating a view of the source. */
  static readonly LOOP_COPY_LIMIT = LOOP_COPY_LIMIT;

  minor = BinaryWriter.NEWEST_MINOR;
  validates = false;
  private path: number[] | undefined;
  private buffer: Uint8Array;
  private maxCapacity = Infinity;
  private dataView: DataView | undefined;
  protected offset = 0;

  constructor(capacity = WRITER_CAPACITY) {
    this.buffer = new Uint8Array(capacity);
  }

  static encodeBounded(limit: number, encode: (writer: BinaryWriter) => void): Uint8Array | undefined {
    if (!Number.isSafeInteger(limit) || limit < 0) throw new RangeError('Invalid byte limit');

    // UTF-8 encoding reserves three bytes per UTF-16 code unit before measuring the output.
    const capacity = limit * MAX_UTF8_BYTES_PER_UNIT + MAX_U64_BYTES;
    const writer = new BinaryWriter(Math.min(WRITER_CAPACITY, capacity));

    writer.maxCapacity = capacity;
    try {
      encode(writer);
    } catch (error) {
      if (error === CAPACITY_OVERFLOW) return undefined;
      throw error;
    }

    return writer.size <= limit ? writer.copyBytes() : undefined;
  }

  enterImportMinor(minors: readonly number[]): number {
    const importerMinor = this.minor;

    this.minor = ImportMinorMapping.resolve(minors, importerMinor);

    return importerMinor;
  }

  get size(): number {
    return this.offset;
  }

  private get view(): DataView {
    this.dataView ??= new DataView(this.buffer.buffer);

    return this.dataView;
  }

  private ensureCapacity(length: number): void {
    const requiredLength = this.offset + length;

    if (requiredLength <= this.buffer.length) return;
    this.grow(requiredLength);
  }

  private grow(requiredLength: number): void {
    if (requiredLength > this.maxCapacity) throw CAPACITY_OVERFLOW;

    let capacity = Math.max(this.buffer.length, 1);

    while (capacity < requiredLength) capacity *= GROWTH_FACTOR;

    const buffer = new Uint8Array(Math.min(capacity, this.maxCapacity));

    buffer.set(this.buffer.subarray(0, this.offset));
    this.buffer = buffer;
    this.dataView = undefined;
  }

  writeByte(value: number): void {
    this.ensureCapacity(1);
    this.buffer[this.offset++] = value;
  }

  writeRaw(value: Uint8Array): void {
    this.ensureCapacity(value.length);
    this.buffer.set(value, this.offset);
    this.offset += value.length;
  }

  /** Copy only the written bytes. Reject a size change since the caller checked the source. */
  writeFrom(source: BinaryWriter, size = source.offset): void {
    const bytes = source.buffer;

    if (
      !Number.isSafeInteger(size) ||
      size < 0 ||
      size !== source.offset ||
      (size > 0 && bytes[size - 1] === undefined)
    )
      throw new RangeError('Invalid written byte count');
    this.writeRawRange(bytes, 0, size);
  }

  writeRawRange(source: Uint8Array, start: number, end: number): void {
    const length = end - start;

    this.ensureCapacity(length);
    if (length > LOOP_COPY_LIMIT) {
      this.buffer.set(source.subarray(start, end), this.offset);
      this.offset += length;

      return;
    }

    const buffer = this.buffer;
    let offset = this.offset;

    for (let index = start; index < end; index++) buffer[offset++] = source[index]!;
    this.offset = offset;
  }

  validate(validates: boolean): void {
    this.validates = validates;
    if (this.path === undefined) return;
    this.path.length = 0;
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

  writeValidatedLength(length: number, min: number, max: number): void {
    if (this.validates) FieldValidation.validateLength(this.path, length, min, max);
    this.writeLength(length);
  }

  writeValidatedString(value: string, min: number, max: number, pattern?: Pattern): void {
    const start = this.offset;

    this.writeString(value);
    if (!this.validates) return;

    let payloadStart = start;

    while ((this.buffer[payloadStart++]! & CONTINUATION) !== 0);
    FieldValidation.validateLength(this.path, this.offset - payloadStart, min, max);
    FieldValidation.validatePattern(this.path, pattern, this.buffer, payloadStart, this.offset);
  }

  writeValidatedBytes(value: Uint8Array, min: number, max: number): void {
    if (this.validates) FieldValidation.validateLength(this.path, value.length, min, max);
    this.writeBytes(value);
  }

  validateRange<T extends number | bigint>(value: T, min: number | bigint, max: number | bigint): T {
    return this.validates ? FieldValidation.validateRange(this.path, value, min, max) : value;
  }

  writeBytes(value: Uint8Array): void {
    this.writeLength(value.length);
    this.writeRaw(value);
  }

  writeBool(value: boolean): void {
    this.writeByte(value ? TRUE_BYTE : FALSE_BYTE);
  }

  writeVaruint(value: number): void {
    this.writeRawVaruint(BinaryWriter.requireInteger(value, 0, U32_MAX));
  }

  private writeRawVaruint(value: number): void {
    if (value < CONTINUATION) {
      this.writeByte(value);

      return;
    }

    this.ensureCapacity(MAX_U64_BYTES);

    const buffer = this.buffer;
    let offset = this.offset;

    while (value >= U32_RANGE) {
      buffer[offset++] = (value % BYTE_RANGE) | CONTINUATION;
      value = Math.floor(value / BYTE_RANGE);
    }

    while (value >= CONTINUATION) {
      buffer[offset++] = (value & PAYLOAD) | CONTINUATION;
      value >>>= SHIFT;
    }

    buffer[offset++] = value;
    this.offset = offset;
  }

  writeVarint(value: number): void {
    BinaryWriter.requireInteger(value, I32_MIN, I32_MAX);
    this.writeRawVaruint(((value << 1) ^ (value >> 31)) >>> 0);
  }

  writeVaruint64(value: bigint): void {
    BinaryWriter.requireBigInteger(value, 0n, U64_MAX);

    if (value < 0x80n) {
      this.writeByte(Number(value));

      return;
    }

    if (value <= 0xffff_ffffn) {
      this.writeRawVaruint(Number(value));

      return;
    }

    this.ensureCapacity(MAX_U64_BYTES);

    const buffer = this.buffer;
    let offset = this.offset;
    const low = Number(value & 0xffff_ffffn);
    const high = Number(value >> 32n);

    buffer[offset++] = (low & PAYLOAD) | CONTINUATION;
    buffer[offset++] = ((low >>> 7) & PAYLOAD) | CONTINUATION;
    buffer[offset++] = ((low >>> 14) & PAYLOAD) | CONTINUATION;
    buffer[offset++] = ((low >>> 21) & PAYLOAD) | CONTINUATION;

    const mid = (low >>> 28) | ((high & 0x7) << 4);
    let remaining = high >>> 3;

    if (remaining === 0) {
      buffer[offset++] = mid;
      this.offset = offset;

      return;
    }

    buffer[offset++] = mid | CONTINUATION;
    while (remaining >= CONTINUATION) {
      buffer[offset++] = (remaining & PAYLOAD) | CONTINUATION;
      remaining >>>= SHIFT;
    }

    buffer[offset++] = remaining;
    this.offset = offset;
  }

  writeLength(length: number): void {
    this.writeRawVaruint(BinaryWriter.requireInteger(length, 0, U32_MAX));
  }

  writeUtf16Le(value: string): void {
    if (isWellFormed === undefined ? LONE_SURROGATE.test(value) : !isWellFormed.call(value))
      throw new TypeError(ERR_LONE_SURROGATE);

    const length = value.length * Uint16Array.BYTES_PER_ELEMENT;

    this.writeLength(length);
    this.ensureCapacity(length);
    if (NodeBuffer !== undefined) {
      NodeBuffer.from(this.buffer.buffer, this.buffer.byteOffset + this.offset, length).write(value, 'utf16le');
      this.offset += length;

      return;
    }

    for (let index = 0; index < value.length; index++) {
      const unit = value.charCodeAt(index);

      this.buffer[this.offset++] = unit;
      this.buffer[this.offset++] = unit >>> 8;
    }
  }

  writeValidatedUtf16Le(value: string, min: number, max: number, pattern?: Pattern): void {
    this.writeUtf16Le(value);
    if (!this.validates) return;

    FieldValidation.validateText(this.path, value, min, max, pattern);
  }

  writeString(value: string): void {
    if (value.length <= shortStringLimit && this.writeAscii(value)) return;
    if (isWellFormed === undefined ? LONE_SURROGATE.test(value) : !isWellFormed.call(value))
      throw new TypeError(ERR_LONE_SURROGATE);

    const maxLength = value.length * MAX_UTF8_BYTES_PER_UNIT;

    this.ensureCapacity(Math.max(MAX_U64_BYTES, MAX_U32_BYTES + maxLength));

    // Reserve the widest possible header for this string, so even the longest
    // encoding cannot overwrite the first bytes of the payload.
    const payloadStart = this.offset + BinaryWriter.getVaruintSize(Math.min(maxLength, U32_MAX));
    const byteLength =
      utf8Write === undefined
        ? encoder.encodeInto(value, this.buffer.subarray(payloadStart)).written
        : utf8Write.call(this.buffer, value, payloadStart, this.buffer.length - payloadStart);

    this.writeRawVaruint(byteLength);
    if (this.offset !== payloadStart) this.buffer.copyWithin(this.offset, payloadStart, payloadStart + byteLength);
    this.offset += byteLength;
  }

  private writeAscii(value: string): boolean {
    const start = this.offset;

    this.ensureCapacity(MAX_U32_BYTES + value.length);
    this.writeRawVaruint(value.length);

    const buffer = this.buffer;
    let offset = this.offset;

    for (let index = 0; index < value.length; index++) {
      const unit = value.charCodeAt(index);

      if (unit >= ASCII_LIMIT) {
        this.offset = start;

        return false;
      }

      buffer[offset++] = unit;
    }

    this.offset = offset;

    return true;
  }

  writeChar(value: string): void {
    const code = value.codePointAt(0);

    if (
      code === undefined ||
      value.length !== (code > BMP_END ? 2 : 1) ||
      code > MAX_CODE_POINT ||
      (code >= SURROGATE_START && code <= SURROGATE_END)
    ) {
      throw new RangeError(ERR_CHARACTER);
    }

    this.writeRawVaruint(code);
  }

  writeU8(value: number): void {
    this.writeByte(BinaryWriter.requireInteger(value, 0, U8_MAX));
  }

  writeI8(value: number): void {
    this.writeByte(BinaryWriter.requireInteger(value, I8_MIN, I8_MAX) & U8_MAX);
  }

  writeU16(value: number): void {
    this.writeRawVaruint(BinaryWriter.requireInteger(value, 0, U16_MAX));
  }

  writeU32(value: number): void {
    this.writeRawVaruint(BinaryWriter.requireInteger(value, 0, U32_MAX));
  }

  writeU64(value: bigint): void {
    this.writeVaruint64(value);
  }

  writeI16(value: number): void {
    BinaryWriter.requireInteger(value, I16_MIN, I16_MAX);
    this.writeRawVaruint(((value << 1) ^ (value >> 31)) >>> 0);
  }

  writeI32(value: number): void {
    this.writeVarint(value);
  }

  writeI64(value: bigint): void {
    const number = typeof value === 'bigint' ? Number(value) : NaN;

    if (number <= ZIGZAG_SAFE_LIMIT && number >= -ZIGZAG_SAFE_LIMIT) {
      this.writeRawVaruint(number < 0 ? -number * 2 - 1 : number * 2);

      return;
    }

    BinaryWriter.requireBigInteger(value, I64_MIN, I64_MAX);
    this.writeVaruint64(value < 0n ? (-value << ZIGZAG_SHIFT) - BIGINT_ONE : value << ZIGZAG_SHIFT);
  }

  writeF32(value: number): void {
    this.ensureCapacity(F32_BYTES);
    this.view.setFloat32(this.offset, value, LITTLE_ENDIAN);
    this.offset += F32_BYTES;
  }

  writeF64(value: number): void {
    this.ensureCapacity(F64_BYTES);
    this.view.setFloat64(this.offset, value, LITTLE_ENDIAN);
    this.offset += F64_BYTES;
  }

  writeFixed32(value: number): void {
    this.writeU32Le(BinaryWriter.requireInteger(value, 0, U32_MAX));
  }

  writeFixed64(value: bigint): void {
    BinaryWriter.requireBigInteger(value, 0n, U64_MAX);
    this.writeU32Le(Number(value & U32_MASK));
    this.writeU32Le(Number(value >> BIGINT_WORD_BITS));
  }

  private writeU32Le(value: number): void {
    this.ensureCapacity(U32_BYTES);

    const buffer = this.buffer;
    let offset = this.offset;

    for (let index = 0; index < U32_BYTES; index++) {
      buffer[offset++] = (value >>> (index * BYTE_BITS)) & U8_MAX;
    }

    this.offset = offset;
  }

  private static getVaruintSize(length: number): number {
    let size = 1;

    for (let remainder = length >>> SHIFT; remainder > 0; remainder >>>= SHIFT) size++;

    return size;
  }

  finishLength(offset: number): void {
    const length = this.offset - offset - 1;

    BinaryWriter.requireInteger(length, 0, U32_MAX);
    if (length < CONTINUATION) {
      this.buffer[offset] = length;

      return;
    }

    const size = BinaryWriter.getVaruintSize(length);
    const end = this.offset;

    this.ensureCapacity(size - 1);

    const buffer = this.buffer;

    buffer.copyWithin(offset + size, offset + 1, end);

    let remainder = length;

    for (let index = offset; index < offset + size - 1; index++) {
      buffer[index] = (remainder & PAYLOAD) | CONTINUATION;
      remainder >>>= SHIFT;
    }

    buffer[offset + size - 1] = remainder;
    this.offset = end + size - 1;
  }

  truncate(length: number): void {
    this.offset = Math.min(this.offset, length);
  }

  reset(): void {
    this.offset = 0;
  }

  /** Copies the prefix bytes and reserves capacity for the remainingBytes payload. */
  static fromPrefix(prefix: BinaryWriter, remainingBytes: number): BinaryWriter {
    const writer = new BinaryWriter(prefix.offset + remainingBytes);

    writer.writeFrom(prefix);

    return writer;
  }

  /** Read a written byte without creating a view or exposing unwritten capacity. */
  static getByte(source: BinaryWriter, index: number): number | undefined {
    return Number.isInteger(index) && index >= 0 && index < source.offset ? source.buffer[index] : undefined;
  }

  getBytes(): Uint8Array {
    return this.offset === this.buffer.length ? this.buffer : this.buffer.subarray(0, this.offset);
  }

  copyBytes(): Uint8Array {
    return this.buffer.slice(0, this.offset);
  }

  private static requireInteger(value: number, minimum: number, maximum: number): number {
    if (!Number.isSafeInteger(value) || value < minimum || value > maximum) {
      throw new RangeError(`${value} isn't a supported integer`);
    }

    return value;
  }

  private static requireBigInteger(value: bigint, minimum: bigint, maximum: bigint): bigint {
    if (typeof value !== 'bigint' || value < minimum || value > maximum) {
      throw new RangeError(`${String(value)} isn't a supported integer`);
    }

    return value;
  }
}
