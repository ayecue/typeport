import { Requirement, type Pattern } from '@typeport/typedef-core';

import { CURSOR_SAFE, isCursorSafe } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

const UTF8_ENCODER = new TextEncoder();
const NodeBuffer = (globalThis as { Buffer?: { byteLength?(text: string, encoding: 'utf8'): number } }).Buffer;
const utf8ByteLength = NodeBuffer?.byteLength;

function measureUtf8Length(text: string): number {
  if (utf8ByteLength !== undefined) return utf8ByteLength(text, 'utf8');

  let length = 0;

  for (let index = 0; index < text.length; index++) {
    const code = text.charCodeAt(index);

    if (code < 0x80) length += 1;
    else if (code < 0x800) length += 2;
    else if (code >= 0xd800 && code <= 0xdbff) {
      length += 4;
      index++;
    } else length += 3;
  }

  return length;
}

export type MeasurableValue =
  string | Uint8Array | readonly unknown[] | ReadonlyMap<unknown, unknown> | Record<string, unknown>;

export class JsonRangeCheck<T extends number | bigint> implements JsonValueCodec<T> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.codec);
  }

  constructor(
    readonly codec: JsonValueCodec<T>,
    readonly min: T | number,
    readonly max: T | number
  ) {}

  write(writer: JsonWriter, value: T): void {
    this.codec.write(writer, value);
  }

  read(reader: JsonReader): T {
    const value = this.codec.read(reader);

    if (!reader.validates) return value;

    if (value < this.min) throw reader.failValidation(Requirement.Minimum, this.min);

    if (value > this.max) throw reader.failValidation(Requirement.Maximum, this.max);

    return value;
  }
}

/** A string's length counts its UTF-8 bytes. */
export class JsonLengthCheck<T extends MeasurableValue> implements JsonValueCodec<T> {
  get [CURSOR_SAFE](): boolean {
    return isCursorSafe(this.codec);
  }

  constructor(
    readonly codec: JsonValueCodec<T>,
    readonly min: number,
    readonly max: number,
    readonly pattern?: Pattern
  ) {}

  static measure(value: MeasurableValue): number {
    if (typeof value === 'string') return measureUtf8Length(value);

    if (value instanceof Uint8Array || Array.isArray(value)) return value.length;

    if (value instanceof Map) return value.size;

    return Object.keys(value).length;
  }

  write(writer: JsonWriter, value: T): void {
    this.codec.write(writer, value);
  }

  read(reader: JsonReader): T {
    const value = this.codec.read(reader);

    if (!reader.validates) return value;

    if (this.pattern !== undefined && typeof value === 'string') {
      const bytes = UTF8_ENCODER.encode(value);

      if (bytes.length < this.min) throw reader.failValidation(Requirement.MinLength, this.min);

      if (bytes.length > this.max) throw reader.failValidation(Requirement.MaxLength, this.max);

      if (!this.pattern.matches(bytes, 0, bytes.length)) throw reader.failValidation(Requirement.Pattern);

      return value;
    }

    const length = JsonLengthCheck.measure(value);

    if (length < this.min) throw reader.failValidation(Requirement.MinLength, this.min);

    if (length > this.max) throw reader.failValidation(Requirement.MaxLength, this.max);

    return value;
  }
}
