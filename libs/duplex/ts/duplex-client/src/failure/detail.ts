import type { VersionNumber } from '@typeport/duplex-core';
import type { VersionConflict } from './conflict.js';
import type { VersionSubject } from './subject.js';

export interface VersionRefusalDetail {
  readonly provider: VersionNumber;
  readonly client: VersionNumber;
  readonly providerMajors: readonly number[];
  readonly subject: VersionSubject;
  readonly conflict: VersionConflict;
}
