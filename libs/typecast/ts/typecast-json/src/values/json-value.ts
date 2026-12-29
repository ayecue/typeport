import type { Pattern } from '@typeport/typedef-core';

import type { JsonWriter } from '../write/writer.js';
import type { JsonClass, JsonEnumerationNamespace, JsonValueCodec } from './codec.js';
import { JsonListCodec, JsonMapCodec, JsonNullableCodec, JsonRecordCodec } from './collection-codecs.js';
import { JsonDeclarationCodec } from './declaration-codec.js';
import { JsonEnumerationCodec } from './enumeration-codec.js';
import { JsonImportCodec } from './import-codec.js';
import { FloatWidth, JsonFloatCodec, JsonIntegerCodec, JsonWideIntegerCodec } from './number-codecs.js';
import { JsonLengthCheck, JsonRangeCheck, type MeasurableValue } from './requirement-codecs.js';
import { JsonBoolCodec, JsonBytesCodec, JsonCharCodec, JsonStringCodec } from './scalar-codecs.js';

export class JsonValue {
  static readonly bool: JsonValueCodec<boolean> = new JsonBoolCodec();
  static readonly char: JsonValueCodec<string> = new JsonCharCodec();
  static readonly string: JsonValueCodec<string> = new JsonStringCodec();
  static readonly bytes: JsonValueCodec<Uint8Array> = new JsonBytesCodec();
  static readonly u8: JsonValueCodec<number> = new JsonIntegerCodec(0, 0xff);
  static readonly u16: JsonValueCodec<number> = new JsonIntegerCodec(0, 0xffff);
  static readonly u32: JsonValueCodec<number> = new JsonIntegerCodec(0, 0xffff_ffff);
  static readonly i8: JsonValueCodec<number> = new JsonIntegerCodec(-0x80, 0x7f);
  static readonly i16: JsonValueCodec<number> = new JsonIntegerCodec(-0x8000, 0x7fff);
  static readonly i32: JsonValueCodec<number> = new JsonIntegerCodec(-0x8000_0000, 0x7fff_ffff);
  static readonly u64: JsonValueCodec<bigint> = new JsonWideIntegerCodec(0n, 0xffff_ffff_ffff_ffffn);
  static readonly i64: JsonValueCodec<bigint> = new JsonWideIntegerCodec(
    -0x8000_0000_0000_0000n,
    0x7fff_ffff_ffff_ffffn
  );

  static readonly f32: JsonValueCodec<number> = new JsonFloatCodec(FloatWidth.F32);
  static readonly f64: JsonValueCodec<number> = new JsonFloatCodec(FloatWidth.F64);

  static createNullable<T>(inner: JsonValueCodec<T>): JsonValueCodec<T | null> {
    return new JsonNullableCodec(inner);
  }

  static createList<T>(item: JsonValueCodec<T>): JsonValueCodec<T[]> {
    return new JsonListCodec(item);
  }

  static createRecord<V>(key: JsonValueCodec<string>, value: JsonValueCodec<V>): JsonValueCodec<Record<string, V>> {
    return new JsonRecordCodec(key, value);
  }

  static createMap<K extends number, V>(
    key: JsonEnumerationCodec<K>,
    value: JsonValueCodec<V>
  ): JsonValueCodec<ReadonlyMap<K, V>> {
    return new JsonMapCodec(key, value);
  }

  static createDeclaredCodec<T extends { writeJson(writer: JsonWriter): void }>(
    getType: () => JsonClass<T>
  ): JsonValueCodec<T> {
    return new JsonDeclarationCodec(getType);
  }

  static createImport<T>(inner: JsonValueCodec<T>, minors: readonly number[]): JsonValueCodec<T> {
    return new JsonImportCodec(inner, minors);
  }

  static createEnumeration<T extends number>(
    name: string,
    getType: () => JsonEnumerationNamespace
  ): JsonEnumerationCodec<T> {
    return new JsonEnumerationCodec(name, getType);
  }

  static createRangeCheck<T extends number | bigint>(
    codec: JsonValueCodec<T>,
    min: T | number,
    max: T | number
  ): JsonValueCodec<T> {
    return new JsonRangeCheck(codec, min, max);
  }

  static createLengthCheck<T extends MeasurableValue>(
    codec: JsonValueCodec<T>,
    min: number,
    max: number,
    pattern?: Pattern
  ): JsonValueCodec<T> {
    return new JsonLengthCheck(codec, min, max, pattern);
  }
}
