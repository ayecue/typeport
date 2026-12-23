import { describe, expect, it } from 'vitest';

import { JsonDecodeError, JsonLocation, JsonReader, JsonStruct, JsonValue } from '../../src/index.js';
import { writeValue } from '../support/values.js';

describe('JsonReader', () => {
  it('distinguishes missing fields from inherited Object properties', () => {
    class Example {
      static readonly jsonFields = [
        { property: 'toString', mandatory: true, codec: JsonValue.string },
        { property: 'valueOf', fill: { constant: 7 }, codec: JsonValue.u32 },
        { property: 'hasOwnProperty', codec: JsonValue.bool }
      ];

      static readonly jsonStruct: JsonStruct<Example> = new JsonStruct(Example, 'Example');
      constructor(readonly body: Record<string, unknown>) {}
    }
    expect(() => Example.jsonStruct.read(JsonReader.parse('{}'))).toThrow('`toString` is missing');

    const { body } = Example.jsonStruct.read(JsonReader.parse('{"toString":"ok"}'));

    expect(body).toEqual({ toString: 'ok', valueOf: 7 });
    expect(body['hasOwnProperty']).toBeUndefined();
  });

  it('should read 64-bit integers from strings', () => {
    expect(writeValue(JsonValue.u64, 0xffff_ffff_ffff_ffffn)).toBe('"18446744073709551615"');
    expect(JsonValue.i64.read(JsonReader.parse('"-9007199254740993"'))).toBe(-9_007_199_254_740_993n);
    expect(() => JsonValue.u64.read(JsonReader.parse('7'))).toThrow(JsonDecodeError);
  });

  it('should reject fractions and numbers out of range for integers', () => {
    expect(() => JsonValue.u32.read(JsonReader.parse('1.5'))).toThrow('expected an integer, not a fraction');
    expect(() => JsonValue.u8.read(JsonReader.parse('256'))).toThrow('line 1, column 1: the number is out of range');
  });

  it('should read bytes from base64', () => {
    const bytes = Uint8Array.of(0, 1, 254, 255);

    expect(writeValue(JsonValue.bytes, bytes)).toBe('"AAH+/w=="');
    expect(JsonValue.bytes.read(JsonReader.parse('"AAH+/w=="'))).toEqual(bytes);
    expect(() => JsonValue.bytes.read(JsonReader.parse('"*"'))).toThrow("the string isn't base64");
  });

  it('should read escapes and surrogate pairs', () => {
    expect(JsonValue.string.read(JsonReader.parse('"a\\"\\\\\\/\\b\\f\\n\\r\\t\\u00e9\\ud83d\\ude00"'))).toBe(
      'a"\\/\b\f\n\r\té😀'
    );
    expect(() => JsonValue.string.read(JsonReader.parse('"\\ud83d"'))).toThrow('an unpaired surrogate');
  });

  it('should report the line and column of a syntax error', () => {
    const list = JsonValue.createList(JsonValue.u8);

    expect(() => list.read(JsonReader.parse('[\n  1,\n  2 3]'))).toThrow(
      new JsonDecodeError('expected `,` or `]`', new JsonLocation('', 3, 5))
    );
    expect(() => list.read(JsonReader.parse('[1] 2'))).toThrow(
      new JsonDecodeError('the document continues after its value', new JsonLocation('', 1, 5))
    );
    expect(() => JsonValue.string.read(JsonReader.parse('"é\u0001"'))).toThrow(
      new JsonDecodeError('a string contains an unescaped control character', new JsonLocation('', 1, 3))
    );
  });

  it('should reject documents nested too deep', () => {
    const document = '['.repeat(300) + ']'.repeat(300);

    expect(() => JsonValue.createList(JsonValue.u8).read(JsonReader.parse(document))).toThrow(
      'value nesting exceeds 256 levels'
    );
  });

  it('should refuse input that is not UTF-8', () => {
    expect(() => JsonValue.string.read(JsonReader.parse(Uint8Array.of(0x22, 0xff, 0x22)))).toThrow(
      "the input isn't UTF-8"
    );
  });

  it('should read the later entry of a key that appears twice', () => {
    const record = JsonValue.createRecord(JsonValue.string, JsonValue.u8).read(JsonReader.parse('{"a":1,"a":2}'));

    expect(record).toEqual({ a: 2 });
  });

  it('should report an unpaired surrogate of a string it reads', () => {
    expect(() => JsonValue.createList(JsonValue.string).read(JsonReader.parse('["a", "b\\udc00"]'))).toThrow(
      'line 1, column 15: an unpaired surrogate'
    );
  });

  it('should read a `__proto__` key as an entry of a record', () => {
    const record = JsonValue.createRecord(JsonValue.string, JsonValue.u8).read(JsonReader.parse('{"__proto__":1}'));

    expect(Object.keys(record)).toEqual(['__proto__']);
    expect(Object.getPrototypeOf(record)).toBe(Object.prototype);
  });
});
