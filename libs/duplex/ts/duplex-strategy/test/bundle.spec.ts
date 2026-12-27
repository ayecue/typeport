import { describe, expect, it } from 'vitest';
import { Bundle, COMMON_BUNDLE_ID } from '../src/index.js';

describe('Bundle', () => {
  it('should identify the common bundle outside the range of keys', () => {
    expect(Bundle.getId(Bundle.COMMON)).toBe(COMMON_BUNDLE_ID);
    expect(COMMON_BUNDLE_ID).toBeLessThan(0);
  });

  it('should identify a keyed bundle by its key', () => {
    expect(Bundle.getId(Bundle.createWithKey(0))).toBe(0);
    expect(Bundle.getId(Bundle.createWithKey(0xffff_ffff))).toBe(0xffff_ffff);
  });

  it('should allocate a fresh object for each keyed bundle', () => {
    const first = Bundle.createWithKey(42);
    const second = Bundle.createWithKey(42);

    expect(first).toEqual({ key: 42 });
    expect(second).toEqual(first);
    expect(second).not.toBe(first);
  });
});
