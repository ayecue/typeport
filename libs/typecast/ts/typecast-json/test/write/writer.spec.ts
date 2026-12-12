import { describe, expect, it } from 'vitest';

import { JsonEncodeError, JsonEncodeFailure, JsonValue, JsonWriter } from '../../src/index.js';
import { writeValue } from '../support/values.js';

describe('JsonWriter', () => {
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

  it('should refuse values outside their type', () => {
    const outOfRangeError = new JsonEncodeError(JsonEncodeFailure.OutOfRange);

    expect(() => writeValue(JsonValue.u8, 256)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.u8, 1.5)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.i64, 2n ** 63n)).toThrow(outOfRangeError);
    expect(() => writeValue(JsonValue.char, 'ab')).toThrow(outOfRangeError);
  });
});
