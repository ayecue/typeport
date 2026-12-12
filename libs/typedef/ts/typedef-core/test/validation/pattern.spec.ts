import { describe, expect, it } from 'vitest';

import { createLowercasePattern } from '../support/pattern.js';

describe('Pattern', () => {
  it('should match only texts of its pattern', () => {
    const pattern = createLowercasePattern();
    const encoder = new TextEncoder();

    const matches = ['abc', '', 'aBc', 'a1'].map((text) => {
      const bytes = encoder.encode(text);

      return pattern.matches(bytes, 0, bytes.length);
    });

    expect(matches).toEqual([true, false, false, false]);
  });

  it('should match a part of the bytes', () => {
    const bytes = new TextEncoder().encode('1ab2');

    expect(createLowercasePattern().matches(bytes, 1, 3)).toBe(true);
  });
});
