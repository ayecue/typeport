import assert from 'node:assert/strict';
import { test } from 'node:test';

import { listAbsentFileTargets } from './package-files.mjs';

test('names the field path of every target the package lacks', () => {
  const manifest = {
    main: './dist/index.js',
    types: './dist/index.d.ts',
    exports: {
      '.': { source: './src/index.ts', types: './dist/index.d.ts', default: './dist/index.js' },
      './codecs/*': { import: ['./dist/codecs/*.js', './dist/fallback.js'] },
      './package.json': './package.json',
      './internal/*': null
    },
    bin: { typeport: 'bin/typeport.js' }
  };

  assert.deepEqual(
    listAbsentFileTargets(manifest, ['package.json', 'dist/index.js', 'dist/index.d.ts', 'dist/codecs/json.js']),
    [
      { fieldPath: 'exports["."]["source"]', target: './src/index.ts' },
      { fieldPath: 'exports["./codecs/*"]["import"][1]', target: './dist/fallback.js' },
      { fieldPath: 'bin["typeport"]', target: 'bin/typeport.js' }
    ]
  );
});

test('checks string forms of exports, bin and typings', () => {
  assert.deepEqual(
    listAbsentFileTargets({ exports: './index.js', bin: './cli.js', typings: 'index.d.ts' }, ['index.js']),
    [
      { fieldPath: 'typings', target: 'index.d.ts' },
      { fieldPath: 'bin', target: './cli.js' }
    ]
  );
});

test('finds nothing missing in a manifest without targets', () => {
  assert.deepEqual(
    listAbsentFileTargets({ name: '@typeport/cli-linux-x64-gnu', files: ['bin'] }, ['bin/typeport']),
    []
  );
});

test('marks all internal test-support npm packages as private so pack skips them', async () => {
  const { globSync, readFileSync } = await import('node:fs');
  const { resolve } = await import('node:path');
  const { fileURLToPath } = await import('node:url');
  const root = fileURLToPath(new URL('..', import.meta.url));
  const manifests = globSync('libs/*/ts/*-test-support/package.json', { cwd: root });

  assert.ok(manifests.length >= 3, 'expected typedef, typecast, and duplex test-support packages');
  for (const file of manifests) {
    const pkg = JSON.parse(readFileSync(resolve(root, file), 'utf8'));
    assert.equal(pkg.private, true, `${file} must have "private": true`);
  }
});
