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

test('should_round_trip_generated_values_and_validate_external_test_support', () => {
  cargo('run', '--quiet', '-p', 'sample-provider');
  cargo('test', '--quiet', '-p', 'sample-provider');
});

test('should_compile_generated_rust_without_clippy_warnings', () => {
  cargo('clippy', '--quiet', '--no-deps', '-p', 'sample-provider', '--', '-D', 'warnings', '-W', 'clippy::pedantic');
});

for (const [role, peer] of [
  ['client', 'provider'],
  ['provider', 'client']
]) {
  test(`should_compile_the_${role}_without_the_${peer}`, () => {
    const tree = cargo('tree', '-p', `sample-${role}`, '-e', 'normal', '--prefix', 'none');
    assert.match(tree, new RegExp(`^duplex-${role} `, 'm'));
    assert.doesNotMatch(tree, new RegExp(`^duplex-${peer}[- ]`, 'm'));
    cargo('check', '--quiet', '-p', `sample-${role}`);
  });
}

test('should_install_telemetry_without_either_role', () => {
  const tree = cargo('tree', '-p', 'duplex-opentelemetry', '-e', 'normal', '--prefix', 'none');
  assert.match(tree, /^duplex-opentelemetry /m);
  assert.doesNotMatch(tree, /^duplex-(?:client|provider)[- ]/m);
});

test('should_call_the_generated_provider_over_a_memory_pair', () => {
  cargo('run', '--quiet', '-p', 'call');
});

test('should_register_a_custom_generator_without_the_default_languages', () => {
  cargo('run', '--quiet', '-p', 'summary', '--', 'generate', 'summary', 'provider/schemas/gauge', '--out', 'out');
  assert.match(readFileSync(join(folder, 'out/gauge.txt'), 'utf8'), /^Summary of gauge 1\.1\nimport ruler\ntype Gauge/);
});

test('should_reject_a_newer_generated_code_contract', () => {
  const file = join(provider, 'src/gauge.rs');
  const source = readFileSync(file, 'utf8');
  try {
    writeFileSync(file, source.replaceAll('GENERATED_CODE_0_1', 'GENERATED_CODE_0_2'));
    assert.throws(() => cargo('check', '--quiet', '-p', 'sample-provider'), /error.*GENERATED_CODE_0_2/);
  } finally {
    writeFileSync(file, source);
  }
});
