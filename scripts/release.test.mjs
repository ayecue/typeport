import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  describeRateLimit,
  isDuplicateVersionConflict,
  listAbsentCrates,
  orderByDependencies,
  parsePublishSteps,
  parseRetryTime
} from './release.mjs';

const releaseScript = resolve(dirname(fileURLToPath(import.meta.url)), 'release.mjs');
const TOKEN_NAMES = ['CARGO_REGISTRY_TOKEN', 'NPM_TOKEN', 'NUGET_API_KEY', 'GITHUB_TOKEN'];

function runPublishDryRun(testFolder, extraArgs = []) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !TOKEN_NAMES.includes(name)));

  return spawnSync(
    process.execPath,
    [
      releaseScript,
      'publish',
      '--artifacts',
      join(testFolder, 'artifacts'),
      '--env-file',
      join(testFolder, '.env'),
      '--dry-run',
      ...extraArgs
    ],
    { encoding: 'utf8', env }
  );
}

function createTestFolder(t) {
  const testFolder = mkdtempSync(join(tmpdir(), 'typeport-release-'));

  t.after(() => rmSync(testFolder, { recursive: true, force: true }));

  return testFolder;
}

test('refuses an env file that git tracks', (t) => {
  const testFolder = createTestFolder(t);
  const git = (...args) => execFileSync('git', args, { cwd: testFolder, stdio: 'ignore' });

  git('init', '--quiet');
  writeFileSync(join(testFolder, '.env'), 'CARGO_REGISTRY_TOKEN=\n');
  git('add', '.env');

  const result = runPublishDryRun(testFolder);

  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /\.env is tracked by git, but it carries tokens: `git rm --cached \.env`/);
});

test('names every token unset in the env file and environment', (t) => {
  const testFolder = createTestFolder(t);

  writeFileSync(join(testFolder, '.env'), 'CARGO_REGISTRY_TOKEN=dummy\nNPM_TOKEN=\n');

  const result = runPublishDryRun(testFolder);

  assert.notEqual(result.status, 0);
  assert.match(
    result.stderr,
    /publishing needs NPM_TOKEN \(npm\), NUGET_API_KEY \(NuGet\), GITHUB_TOKEN \(the GitHub release\), which are unset in .*\.env and the environment/
  );
  assert.doesNotMatch(result.stderr, /dummy/);
});

test('names the line of a malformed env file without its value', (t) => {
  const testFolder = createTestFolder(t);

  writeFileSync(join(testFolder, '.env'), '# Tokens.\nCARGO_REGISTRY_TOKEN=a\nsecret-value\n');

  const result = runPublishDryRun(testFolder);

  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /line 3 of the env file is not `NAME=value`/);
  assert.doesNotMatch(result.stderr, /secret-value/);
});

test('reads the retry time of a crates.io rate limit', () => {
  const stderr = [
    '   Uploading duplex-rs v0.1.0 (/typeport/libs/duplex/rs)',
    'error: failed to publish duplex-rs v0.1.0 to registry at https://crates.io',
    '',
    'Caused by:',
    '  the remote server responded with an error (status 429 Too Many Requests): You have published too many new',
    '  crates in a short period of time. Please try again after Sat, 12 Dec 2026 14:05:09 GMT and see',
    '  https://crates.io/docs/rate-limits for more information on our rate limits.'
  ].join('\n');

  assert.deepEqual(parseRetryTime(stderr), new Date(Date.UTC(2026, 11, 12, 14, 5, 9)));
});

test('names the crates.io rate limit from its response', () => {
  const newCrateError = [
    '  the remote server responded with an error (status 429 Too Many Requests): You have published too many new',
    '  crates in a short period of time. Please try again after Sat, 12 Dec 2026 14:05:09 GMT and see'
  ].join('\n');
  const crateUpdateError = [
    '  the remote server responded with an error (status 429 Too Many Requests): You have published too many updates',
    '  to existing crates in a short period of time. Please try again after Sat, 12 Dec 2026 14:05:09 GMT and see'
  ].join('\n');

  assert.equal(describeRateLimit(newCrateError), 'crates.io limits new crates');
  assert.equal(describeRateLimit(crateUpdateError), 'crates.io limits updates to existing crates');
  assert.deepEqual(parseRetryTime(crateUpdateError), new Date(Date.UTC(2026, 11, 12, 14, 5, 9)));
  assert.equal(
    describeRateLimit('status 429 Too Many Requests: Please try again after Sat, 12 Dec 2026 14:05:09 GMT'),
    'crates.io limits publishing'
  );
});

test('reads no retry time from other failures', () => {
  assert.equal(parseRetryTime('error: failed to verify package tarball'), undefined);
  assert.equal(
    parseRetryTime(
      'the remote server responded with an error (status 403 Forbidden): try again after Sat, 12 Dec 2026 14:05:09 GMT'
    ),
    undefined
  );
  assert.equal(
    parseRetryTime('status 429 Too Many Requests: Please try again after Xyz, 99 Abc 2026 99:99:99 GMT'),
    undefined
  );
});

test('counts an E409 of the same version as published', () => {
  const stageConflictError = [
    'npm error code E409',
    'npm error 409 Conflict - PUT https://registry.npmjs.org/@typeport%2fduplex-core - Cannot publish over previously staged version "0.1.1"'
  ].join('\n');
  const publishConflictError =
    'npm error code E409\nnpm error Cannot publish over previously published version "0.1.1"';

  assert.equal(isDuplicateVersionConflict(stageConflictError, '0.1.1'), true);
  assert.equal(isDuplicateVersionConflict(publishConflictError, '0.1.1'), true);
  assert.equal(isDuplicateVersionConflict(stageConflictError, '0.1.2'), false);
  assert.equal(isDuplicateVersionConflict(stageConflictError.replace('"0.1.1"', '"0.1.10"'), '0.1.1'), false);
  assert.equal(isDuplicateVersionConflict(stageConflictError.replace(/E409/, 'E403'), '0.1.1'), false);
  assert.equal(
    isDuplicateVersionConflict('npm error code E403\nnpm error 403 Forbidden - OIDC permission denied', '0.1.1'),
    false
  );
});

test('lists the publishable crates whose version the index lacks', async () => {
  const crates = [
    { name: 'typedef', version: '0.1.0', isPublishable: true },
    { name: 'typedef-test-support', version: '0.1.0', isPublishable: false },
    { name: 'duplex-protocol', version: '0.1.0', isPublishable: true },
    { name: 'duplex-rs', version: '0.1.0', isPublishable: true }
  ];
  const index = new Set(['typedef@0.1.0', 'duplex-protocol@0.0.9']);

  assert.deepEqual(await listAbsentCrates(crates, async (name, version) => index.has(`${name}@${version}`)), [
    'duplex-protocol',
    'duplex-rs'
  ]);
});

test('orders packages after the packages of the release they depend on', () => {
  const order = orderByDependencies([
    {
      name: 'Typeport.Duplex.Core.Sources',
      dependencies: ['Typeport.Typecast.Binary.Sources', 'Typeport.Typedef.Core.Sources']
    },
    { name: 'Typeport.Typecast.Binary.Sources', dependencies: ['Typeport.Typedef.Core.Sources'] },
    { name: 'Typeport.Typedef.Core.Sources', dependencies: [] },
    { name: 'Typeport.Tools', dependencies: ['Microsoft.Build'] }
  ]).map(({ name }) => name);

  assert.deepEqual(order, [
    'Typeport.Typedef.Core.Sources',
    'Typeport.Tools',
    'Typeport.Typecast.Binary.Sources',
    'Typeport.Duplex.Core.Sources'
  ]);
  assert.throws(
    () =>
      orderByDependencies([
        { name: 'a', dependencies: ['b'] },
        { name: 'b', dependencies: ['a'] }
      ]),
    /the packages a, b depend on each other/
  );
});

test('needs only the token of the steps --only selects', (t) => {
  const testFolder = createTestFolder(t);

  writeFileSync(join(testFolder, '.env'), 'NPM_TOKEN=dummy\n');

  const result = runPublishDryRun(testFolder, ['--only', 'crates']);

  assert.notEqual(result.status, 0);
  assert.match(
    result.stderr,
    /publishing needs CARGO_REGISTRY_TOKEN \(crates\.io\), which are unset in .*\.env and the environment/
  );
});

test('parses the steps of --only', () => {
  assert.deepEqual([...parsePublishSteps(undefined)], ['crates', 'npm', 'nuget', 'github']);
  assert.deepEqual([...parsePublishSteps('crates')], ['crates']);
  assert.throws(
    () => parsePublishSteps('crates,pypi'),
    /--only takes steps of crates, npm, nuget, github, separated by commas; not `crates,pypi`/
  );
});
