export interface VersionNumber {
  readonly major: number;
  readonly minor: number;
}

export const VersionNumber = {
  isWithin(version: VersionNumber, newer: VersionNumber): boolean {
    return version.major === newer.major && version.minor <= newer.minor;
  },

  selectLowerMinor(version: VersionNumber, other: VersionNumber): VersionNumber {
    return { major: version.major, minor: Math.min(version.minor, other.minor) };
  }
};

export const CORE: VersionNumber = { major: 2, minor: 0 };

export interface VersionInfo {
  readonly fingerprint: number;
  readonly deprecationNote?: string;
  readonly unsupported?: boolean;
}
