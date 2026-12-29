import { JsonEncodeError, JsonEncodeFailure } from '../errors.js';
import { CURSOR_SAFE } from '../read/internal.js';
import type { JsonReader } from '../read/reader.js';
import type { JsonWriter } from '../write/writer.js';
import type { JsonValueCodec } from './codec.js';

const INTEGER = /^-?(0|[1-9][0-9]*)$/;

export class JsonIntegerCodec implements JsonValueCodec<number> {
  readonly [CURSOR_SAFE] = true;
  constructor(
    readonly min: number,
    readonly max: number
  ) {}

  write(writer: JsonWriter, value: number): void {
    if (!Number.isInteger(value) || value < this.min || value > this.max)
      throw new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    writer.writeNumber(value);
  }

  read(reader: JsonReader): number {
    const value = reader.readNumber();

    if (!Number.isInteger(value)) throw reader.fail('expected an integer, not a fraction');

    if (value < this.min || value > this.max) throw reader.fail('the number is out of range');

    return value;
  }
}

/** Written as a string: JSON readers that parse doubles are exact only up to 2^53. */
export class JsonWideIntegerCodec implements JsonValueCodec<bigint> {
  readonly [CURSOR_SAFE] = true;
  constructor(
    readonly min: bigint,
    readonly max: bigint
  ) {}

  write(writer: JsonWriter, value: bigint): void {
    if (value < this.min || value > this.max) throw new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    writer.writeString(value.toString());
  }

  read(reader: JsonReader): bigint {
    const text = reader.readString();

    if (!INTEGER.test(text)) throw reader.fail('expected an integer, not a fraction');

    const value = BigInt(text);

    if (value < this.min || value > this.max) throw reader.fail('the number is out of range');

    return value;
  }
}

export enum FloatWidth {
  F32 = 32,
  F64 = 64
}

export class JsonFloatCodec implements JsonValueCodec<number> {
  readonly [CURSOR_SAFE] = true;
  constructor(readonly bits: FloatWidth) {}

  write(writer: JsonWriter, value: number): void {
    if (this.bits === FloatWidth.F32) writer.writeF32(value);
    else writer.writeNumber(value);
  }

  read(reader: JsonReader): number {
    const number = reader.readNumber();
    const value = this.bits === FloatWidth.F32 ? Math.fround(number) : number;

    if (!Number.isFinite(value)) throw reader.fail('the number is out of range');

    return value;
  }
}
