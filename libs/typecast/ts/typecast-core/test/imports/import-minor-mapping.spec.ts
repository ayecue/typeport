import { describe, expect, it } from 'vitest';

import { ImportMinorMapping } from '../../src/index.js';

describe('ImportMinorMapping', () => {
  it('should resolve entries by importer minor index including mapped zero', () => {
    const minors = [3, 0, 7];
    const mapping = new ImportMinorMapping(minors);

    expect(minors).toHaveLength(3);
    expect(mapping.resolve(0)).toBe(3);
    expect(mapping.resolve(1)).toBe(0);
    expect(mapping.resolve(2)).toBe(7);
    expect(ImportMinorMapping.resolve(minors, 0)).toBe(3);
    expect(ImportMinorMapping.resolve(minors, 1)).toBe(0);
    expect(ImportMinorMapping.resolve(minors, 2)).toBe(7);
  });

  it('should use the last entry for importer minors at or beyond the table length', () => {
    const minors = [4, 9];
    const mapping = new ImportMinorMapping(minors);

    expect(mapping.resolve(2)).toBe(9);
    expect(mapping.resolve(3)).toBe(9);
    expect(mapping.resolve(10_000)).toBe(9);
    expect(mapping.resolve(Number.MAX_SAFE_INTEGER)).toBe(9);
    expect(ImportMinorMapping.resolve(minors, 2)).toBe(9);
    expect(ImportMinorMapping.resolve(minors, 500)).toBe(9);
  });

  it('should fall back to the requested minor for an empty table', () => {
    const minors: readonly number[] = [];
    const mapping = new ImportMinorMapping(minors);

    expect(mapping.resolve(0)).toBe(0);
    expect(mapping.resolve(1)).toBe(1);
    expect(mapping.resolve(64)).toBe(64);
    expect(ImportMinorMapping.resolve([], 0)).toBe(0);
    expect(ImportMinorMapping.resolve([], 17)).toBe(17);
  });

  it('should read frozen tables without mutating them', () => {
    const minors = Object.freeze([0, 0, 5, 5]);
    const mapping = new ImportMinorMapping(minors);

    for (let minor = 0; minor < 8; minor++) mapping.resolve(minor);

    expect(minors).toEqual([0, 0, 5, 5]);
    expect(mapping.resolve(1)).toBe(0);
    expect(mapping.resolve(2)).toBe(5);
    expect(mapping.resolve(4)).toBe(5);
  });

  it('should retain independent tables per instance', () => {
    const first = new ImportMinorMapping([1]);
    const second = new ImportMinorMapping([2, 3]);

    expect(first.resolve(0)).toBe(1);
    expect(first.resolve(1)).toBe(1);
    expect(second.resolve(0)).toBe(2);
    expect(second.resolve(1)).toBe(3);
    expect(second.resolve(2)).toBe(3);
  });
});
