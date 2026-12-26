import { describe, expect, it } from 'vitest';
import { Bundle, COMMON_BUNDLE_ID } from '../src/index.js';

describe('Bundle', () => {
  it('should_identify_the_common_bundle_outside_the_range_of_keys', () => {
    expect(Bundle.getId(Bundle.COMMON)).toBe(COMMON_BUNDLE_ID);
    expect(COMMON_BUNDLE_ID).toBeLessThan(0);
  });

  it('should_identify_a_keyed_bundle_by_its_key', () => {
    expect(Bundle.getId(Bundle.createWithKey(0))).toBe(0);
    expect(Bundle.getId(Bundle.createWithKey(0xffff_ffff))).toBe(0xffff_ffff);
  });
});
