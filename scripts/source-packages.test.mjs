import assert from 'node:assert/strict';
import { test } from 'node:test';

import { listMissingSourcePackages } from './source-packages.mjs';

test('lists the library packages without a source package', () => {
  assert.deepEqual(
    listMissingSourcePackages([
      'Typeport.Duplex.Core',
      'Typeport.Duplex.Core.Sources',
      'Typeport.Duplex.Driver.Stream',
      'Typeport.Tools'
    ]),
    ['Typeport.Duplex.Driver.Stream']
  );
});
