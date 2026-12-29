import { afterEach, describe, expect, it, vi } from 'vitest';

import { Requirement } from '@typeport/typedef-core';
import { createLowercasePattern } from '@typeport/typedef-test-support';

import { JsonReader, JsonValidationError, JsonValue, JsonWriter } from '../../src/index.js';
import { JsonLengthCheck, JsonRangeCheck } from '../../src/values/requirement-codecs.js';

describe('requirement codecs', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.resetModules();
  });

  it('should enforce numeric and bigint range requirements only when validates is enabled', () => {
    const intRange = new JsonRangeCheck(JsonValue.i32, -5, 10);
    const bigRange = new JsonRangeCheck(JsonValue.i64, -10n, 10n);

    // Unvalidated reads succeed even outside bounds
    expect(intRange.read(JsonReader.parse('-99'))).toBe(-99);
    expect(bigRange.read(JsonReader.parse('"99"'))).toBe(99n);

    expect(() => intRange.read(JsonReader.parse('-6', { validates: true }))).toThrow(JsonValidationError);
    expect(() => intRange.read(JsonReader.parse('11', { validates: true }))).toThrow(JsonValidationError);
    expect(intRange.read(JsonReader.parse('10', { validates: true }))).toBe(10);
    expect(() => bigRange.read(JsonReader.parse('"-11"', { validates: true }))).toThrow(JsonValidationError);

    const writer = new JsonWriter();

    intRange.write(writer, 4);
    expect(writer.getText()).toBe('4');
  });

  it('should measure strings, bytes, arrays, maps and records accurately', () => {
    expect(JsonLengthCheck.measure('é😀')).toBe(6);
    expect(JsonLengthCheck.measure(new Uint8Array(5))).toBe(5);
    expect(JsonLengthCheck.measure([1, 2, 3])).toBe(3);
    expect(JsonLengthCheck.measure(new Map([['a', 1]]))).toBe(1);
    expect(JsonLengthCheck.measure({ a: 1, b: 2 })).toBe(2);

    const listCheck = new JsonLengthCheck(JsonValue.createList(JsonValue.u32), 1, 2);

    expect(() => listCheck.read(JsonReader.parse('[]', { validates: true }))).toThrow(JsonValidationError);
    expect(() => listCheck.read(JsonReader.parse('[1,2,3]', { validates: true }))).toThrow(JsonValidationError);
    expect(listCheck.read(JsonReader.parse('[1,2]', { validates: true }))).toEqual([1, 2]);
  });

  it('should validate string pattern and UTF-8 byte lengths including browser fallback without Buffer', async () => {
    const patternCheck = new JsonLengthCheck(JsonValue.string, 1, 4, createLowercasePattern());

    expect(patternCheck.read(JsonReader.parse('"abc"', { validates: true }))).toBe('abc');
    expect(() => patternCheck.read(JsonReader.parse('""', { validates: true }))).toThrow(
      expect.objectContaining({ error: expect.objectContaining({ requirement: Requirement.MinLength }) })
    );
    expect(() => patternCheck.read(JsonReader.parse('"abcde"', { validates: true }))).toThrow(
      expect.objectContaining({ error: expect.objectContaining({ requirement: Requirement.MaxLength }) })
    );
    expect(() => patternCheck.read(JsonReader.parse('"Abc"', { validates: true }))).toThrow(
      expect.objectContaining({ error: expect.objectContaining({ requirement: Requirement.Pattern }) })
    );

    vi.stubGlobal('Buffer', undefined);
    vi.resetModules();

    const { JsonLengthCheck: BrowserLengthCheck } = await import('../../src/values/requirement-codecs.js');

    expect(BrowserLengthCheck.measure('aé東😀')).toBe(1 + 2 + 3 + 4);
  });
});
