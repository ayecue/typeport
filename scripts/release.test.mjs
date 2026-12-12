import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const releaseScript = resolve(dirname(fileURLToPath(import.meta.url)), 'release.mjs');
const TOKEN_NAMES = ['CARGO_REGISTRY_TOKEN', 'NPM_TOKEN', 'NUGET_API_KEY', 'GITHUB_TOKEN'];

function runPublishDryRun(testFolder) {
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
      '--dry-run'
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
