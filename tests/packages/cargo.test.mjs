import assert from 'node:assert/strict';
import { appendFileSync, cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { before, test } from 'node:test';

import { buildCli, copyProtocol, copySchemas, createWorkspace, repository, run, version } from './support.mjs';

const { folder, feed } = createWorkspace('cargo');
const cargo = (...args) => run(folder, 'cargo', ...args);
const provider = join(folder, 'provider');

function unpackCrates() {
  const crates = join(folder, 'crates');
  mkdirSync(crates);
  for (const archive of readdirSync(feed).filter((file) => file.endsWith('.crate'))) {
    run(folder, 'tar', '-xzf', join(feed, archive), '-C', crates);
  }
  return readdirSync(crates).map((name) => {
    assert(name.endsWith(`-${version}`), name);
    return [name.slice(0, -version.length - 1), `crates/${name}`];
  });
}

before(() => {
  cpSync(join(repository, 'examples/custom-language/src'), join(folder, 'summary/src'), { recursive: true });
  const binary = feed
    ? join(folder, 'target/debug', process.platform === 'win32' ? 'typeport.exe' : 'typeport')
    : buildCli();
  process.env.CARGO_TARGET_DIR = join(folder, 'target');
  const crates = feed
    ? unpackCrates()
    : JSON.parse(run(repository, 'cargo', 'metadata', '--no-deps', '--format-version=1')).packages.map((crate) => [
        crate.name,
        dirname(crate.manifest_path)
      ]);
  const paths = new Map(crates);
  const manifest = join(folder, 'Cargo.toml');
  const workspace = readFileSync(manifest, 'utf8');
  writeFileSync(
    manifest,
    workspace.replaceAll(/"crates\/([\w-]+)"/g, (_, name) => {
      assert(paths.has(name), `missing crate ${name}`);
      return JSON.stringify(paths.get(name));
    })
  );
  if (feed) {
    const patches = crates.map(([name, path]) => `${name}.path = ${JSON.stringify(path)}`);
    appendFileSync(manifest, `\n[patch.crates-io]\n${patches.join('\n')}\n`);
    cargo('build', '--quiet', '-p', 'typeport-cli');
  }
  copySchemas(provider);
  copyProtocol(provider, 'calculator');
  copyProtocol(provider, 'tracking');
  cpSync(join(repository, 'tests/typecast/fixtures/minors'), join(provider, 'schemas/minors'), { recursive: true });
  run(provider, binary, 'commit', '--confirmed', 'schemas/camera', 'protocols/text');
  run(provider, binary, 'generate');
  run(provider, binary, 'generate', '--check');
  run(
    provider,
    binary,
    'generate',
    'rs',
    'protocols/calculator',
    '--role',
    'client',
    '--major',
    '1',
    '--out',
    '../client/src'
  );
});

test('should round trip generated values and validate external test support', () => {
  cargo('run', '--quiet', '-p', 'sample-provider');
  cargo('test', '--quiet', '-p', 'sample-provider');
});

test('should compile generated Rust without Clippy warnings', () => {
  cargo('clippy', '--quiet', '--no-deps', '-p', 'sample-provider', '--', '-D', 'warnings', '-W', 'clippy::pedantic');
});

for (const [role, peer] of [
  ['client', 'provider'],
  ['provider', 'client']
]) {
  test(`should compile the ${role} without the ${peer}`, () => {
    const tree = cargo('tree', '-p', `sample-${role}`, '-e', 'normal', '--prefix', 'none');
    assert.match(tree, new RegExp(`^duplex-${role} `, 'm'));
    assert.doesNotMatch(tree, new RegExp(`^duplex-${peer}[- ]`, 'm'));
    cargo('check', '--quiet', '-p', `sample-${role}`);
  });
}

test('should install telemetry without either role', () => {
  const tree = cargo('tree', '-p', 'duplex-opentelemetry', '-e', 'normal', '--prefix', 'none');
  assert.match(tree, /^duplex-opentelemetry /m);
  assert.doesNotMatch(tree, /^duplex-(?:client|provider)[- ]/m);
});

test('should call the generated provider over a memory pair', () => {
  cargo('run', '--quiet', '-p', 'call');
});

test('should register a custom generator without the default languages', () => {
  cargo('run', '--quiet', '-p', 'summary', '--', 'generate', 'summary', 'provider/schemas/gauge', '--out', 'out');
  assert.match(readFileSync(join(folder, 'out/gauge.txt'), 'utf8'), /^Summary of gauge 1\.1\nimport ruler\ntype Gauge/);
});

test('should reject a newer generated code contract', () => {
  const file = join(provider, 'src/gauge.rs');
  const source = readFileSync(file, 'utf8');
  try {
    writeFileSync(file, source.replaceAll('GENERATED_CODE_0_1', 'GENERATED_CODE_0_2'));
    assert.throws(() => cargo('check', '--quiet', '-p', 'sample-provider'), /error.*GENERATED_CODE_0_2/);
  } finally {
    writeFileSync(file, source);
  }
});
