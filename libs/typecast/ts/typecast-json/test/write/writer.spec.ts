import { describe, expect, it } from 'vitest';

import { JsonEncodeError, JsonEncodeFailure, JsonValue, JsonWriter } from '../../src/index.js';
import { writeValue } from '@typeport/typecast-test-support';

describe('JsonWriter', () => {
  it('checks the rounded f32 and preserves its sign', () => {
    expect(() => writeValue(JsonValue.f32, 1e40)).toThrow(JsonEncodeError);
    expect(writeValue(JsonValue.f32, -1e-50)).toBe('-0');
    expect(writeValue(JsonValue.f32, 3.4028234663852886e38)).toBe('3.4028235e+38');
  });

  it('rejects unpaired surrogates in text and keys', () => {
    for (const text of ['\ud800', '\udfff']) {
      expect(() => writeValue(JsonValue.char, text)).toThrow(JsonEncodeError);
      expect(() => writeValue(JsonValue.string, text)).toThrow(JsonEncodeError);
      expect(() => new JsonWriter().writeKey(text)).toThrow(JsonEncodeError);
    }

    expect(writeValue(JsonValue.char, '😀')).toBe('"😀"');
  });

  it('should refuse numbers JSON cannot represent', () => {
    for (const value of [Number.NaN, Number.POSITIVE_INFINITY, Number.NEGATIVE_INFINITY])
      expect(() => writeValue(JsonValue.f64, value)).toThrow(new JsonEncodeError(JsonEncodeFailure.NonFinite));
  });

  it('should write floats as their shortest text', () => {
    expect(writeValue(JsonValue.f32, Math.fround(0.1))).toBe('0.1');
    expect(writeValue(JsonValue.f64, -2.5)).toBe('-2.5');
    expect(writeValue(JsonValue.f64, 3)).toBe('3');
  });

  it('should write strings without bare newlines', () => {
    expect(writeValue(JsonValue.string, 'line\nnext\u0001')).toBe('"line\\nnext\\u0001"');
  });

  it('should separate the values of a reused writer', () => {
    const writer = new JsonWriter();
    const lists = JsonValue.createList(JsonValue.createList(JsonValue.u8));

    JsonValue.createList(JsonValue.u8).write(writer, [1, 2]);
    writer.clear();
    lists.write(writer, [[3], []]);

    expect(writer.getText()).toBe('[[3],[]]');
  });

  it('should write the sign of -0 and up to nine digits of a 32-bit float', () => {
    expect(writeValue(JsonValue.f64, -0)).toBe('-0');
    expect(writeValue(JsonValue.f32, -0)).toBe('-0');
    expect(writeValue(JsonValue.f32, Math.fround(-1.54271855e29))).toBe('-1.54271855e+29');
  });

  it('should write 32-bit floats with the fewest digits that restore them', () => {
    const formatBySearch = (value: number): string => {
      for (let precision = 1; precision < 9; precision++) {
        const number = Number(value.toPrecision(precision));

        if (Math.fround(number) === value) return String(number);
      }

      return String(Number(value.toPrecision(9)));
    };

    const powers = Array.from({ length: 277 }, (_, index) => 2 ** (index - 149));
    const values = [...powers, 1 / 3, 1.1, 123456, 1234567, 16777215, 3e-45, 1e-40, 1.17549435e-38].map(Math.fround);

    for (const value of values) expect(writeValue(JsonValue.f32, value)).toBe(formatBySearch(value));
  });

  it('should refuse values outside their type', () => {
    const outOfRangeError = new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    expect(() => writeValue(JsonValue.u8, 256)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.u8, 1.5)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.i64, 2n ** 63n)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.char, 'ab')).toThrow(outOfRangeError);
  });
});
