import assert from 'node:assert/strict';
import { test } from 'node:test';

import { listLibrariesWithoutSources } from './source-packages.mjs';

test('should list the library packages without a source package', () => {
  assert.deepEqual(
    listLibrariesWithoutSources([
      'Typeport.Duplex.Core',
      'Typeport.Duplex.Core.Sources',
      'Typeport.Duplex.Transport.Stream',
      'Typeport.Tools'
    ]),
    ['Typeport.Duplex.Transport.Stream']
  );
});
