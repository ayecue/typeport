import { describe, expect, it } from 'vitest';

import { CORE } from '../../src/index.js';
import { getVersions } from '../support/protocol.js';

describe('CORE', () => {
  it('should_match_the_latest_core_protocol_version', () => {
    const newestVersion = getVersions().at(-1);

    expect(newestVersion).toEqual([CORE.major, CORE.minor]);
  });
});
