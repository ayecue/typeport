import { describe, expect, it } from 'vitest';

import { JsonReader } from '../src/index.js';
import { Derived, Empty } from './empty.generated.js';
import { writeText } from './support/values.js';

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
