import { describe, expect, it } from 'vitest';

import { Pattern } from '../../src/index.js';
import { createLowercasePattern } from '@typeport/typedef-test-support';

describe('Pattern', () => {
  it('should reject impossible table lengths before allocating the states or slots', () => {
    const data = new Uint8Array(10 + 256 + 7);
    const view = new DataView(data.buffer);

    for (const [states, slots] of [
      [1, 1],
      [0xffffffff, 0],
      [0, 0xffffffff]
    ] as const) {
      view.setUint32(2, states, true);
      view.setUint32(6, slots, true);
      expect(() => Pattern.decode(btoa(String.fromCharCode(...data)))).toThrow(RangeError);
    }
  });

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

  it('should reject an empty slice even inside a matching word', () => {
    const pattern = createLowercasePattern();
    const bytes = new TextEncoder().encode('abc');

    expect(pattern.matches(bytes, 1, 1)).toBe(false);
    expect(pattern.matches(bytes, 0, 0)).toBe(false);
    expect(pattern.matches(bytes, 3, 3)).toBe(false);
  });

  it('should ignore non lowercase bytes outside the requested slice only', () => {
    const pattern = createLowercasePattern();
    const bytes = new TextEncoder().encode('9hello9');

    expect(pattern.matches(bytes, 1, 6)).toBe(true);
    expect(pattern.matches(bytes, 1, 5)).toBe(true);
    expect(pattern.matches(bytes, 2, 5)).toBe(true);
    expect(pattern.matches(bytes, 0, 6)).toBe(false);
    expect(pattern.matches(bytes, 1, 7)).toBe(false);
  });

  it('should enforce ASCII lowercase boundaries and reject NUL and non ASCII UTF-8 bytes', () => {
    const pattern = createLowercasePattern();

    expect(pattern.matches(Uint8Array.of(0x61), 0, 1)).toBe(true);
    expect(pattern.matches(Uint8Array.of(0x7a), 0, 1)).toBe(true);
    expect(pattern.matches(Uint8Array.of(0x60), 0, 1)).toBe(false);
    expect(pattern.matches(Uint8Array.of(0x7b), 0, 1)).toBe(false);
    expect(pattern.matches(Uint8Array.of(0x00), 0, 1)).toBe(false);
    expect(pattern.matches(Uint8Array.of(0xff), 0, 1)).toBe(false);

    const accentedBytes = new TextEncoder().encode('aéa');

    expect(pattern.matches(accentedBytes, 0, 1)).toBe(true);
    expect(pattern.matches(accentedBytes, 0, accentedBytes.byteLength)).toBe(false);
  });

  it('should reject short headers and invalid base64 in Pattern.decode', () => {
    expect(() => Pattern.decode('!!!not-base64!!!')).toThrow();
    expect(() => Pattern.decode('')).toThrow(RangeError);
    expect(() => Pattern.decode(btoa('short'))).toThrow(RangeError);
  });
});
