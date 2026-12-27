import { describe, expect, it } from 'vitest';

import { JsonReader } from '../src/index.js';
import { Derived, Empty } from '@typeport/typecast-test-support/json/empty';
import { writeText } from '@typeport/typecast-test-support';

describe('empty structs', () => {
  it('should write and read a struct with no body fields', () => {
    expect(writeText(new Empty())).toBe('{}');
    expect(Empty.readJson(JsonReader.parse('{}'))).toEqual(new Empty());
  });

  it('should write and read an inherited empty struct', () => {
    expect(writeText(new Derived())).toBe('{}');
    expect(Derived.readJson(JsonReader.parse('{}'))).toEqual(new Derived());
  });
});
