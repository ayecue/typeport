import { describe, expect, it } from 'vitest';

import { CORE, VersionNumber } from '../../src/index.js';

describe('VersionNumber', () => {
  it('should accept only the same major at or below the newer minor', () => {
    const newer = { major: 2, minor: 4 };

    expect(VersionNumber.isWithin({ major: 2, minor: 4 }, newer)).toBe(true);
    expect(VersionNumber.isWithin({ major: 2, minor: 0 }, newer)).toBe(true);
    expect(VersionNumber.isWithin({ major: 2, minor: 5 }, newer)).toBe(false);
    expect(VersionNumber.isWithin({ major: 1, minor: 9 }, newer)).toBe(false);
    expect(VersionNumber.isWithin({ major: 3, minor: 0 }, newer)).toBe(false);
  });

  it('should select the minimum of the two minors under the first version major', () => {
    expect(VersionNumber.selectLowerMinor({ major: 1, minor: 2 }, { major: 1, minor: 5 })).toEqual({
      major: 1,
      minor: 2
    });
    expect(VersionNumber.selectLowerMinor({ major: 1, minor: 7 }, { major: 1, minor: 5 })).toEqual({
      major: 1,
      minor: 5
    });
    expect(VersionNumber.selectLowerMinor({ major: 1, minor: 5 }, { major: 1, minor: 5 })).toEqual({
      major: 1,
      minor: 5
    });
    expect(VersionNumber.selectLowerMinor({ major: 3, minor: 2 }, { major: 1, minor: 4 })).toEqual({
      major: 3,
      minor: 2
    });
    expect(VersionNumber.selectLowerMinor({ major: 1, minor: 4 }, { major: 3, minor: 2 })).toEqual({
      major: 1,
      minor: 2
    });
  });

  it('should return a fresh result without mutating frozen inputs', () => {
    const version = Object.freeze({ major: 1, minor: 8 });
    const other = Object.freeze({ major: 1, minor: 3 });
    const lowerVersion = VersionNumber.selectLowerMinor(version, other);

    expect(lowerVersion).not.toBe(version);
    expect(lowerVersion).not.toBe(other);
    expect(lowerVersion).toEqual({ major: 1, minor: 3 });
    expect(version).toEqual({ major: 1, minor: 8 });
    expect(other).toEqual({ major: 1, minor: 3 });
  });

  it('should describe core as major 2 minor 0 compatible with version helpers', () => {
    expect(CORE).toEqual({ major: 2, minor: 0 });
    expect(VersionNumber.isWithin({ major: CORE.major, minor: 0 }, CORE)).toBe(true);
    expect(VersionNumber.isWithin({ major: CORE.major, minor: 1 }, CORE)).toBe(false);
    expect(VersionNumber.selectLowerMinor({ major: CORE.major, minor: 4 }, CORE)).toEqual({ major: 2, minor: 0 });
  });
});
