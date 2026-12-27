import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { Script } from 'node:vm';

const launcher = fileURLToPath(new URL('../bin/typeport.js', import.meta.url));
const platforms = JSON.parse(readFileSync(new URL('../../platforms.json', import.meta.url)));

test('should_forward_arguments_and_the_binary_exit_status', () => {
  const result = spawnSync(
    process.execPath,
    [
      launcher,
      '-e',
      'console.log(JSON.stringify(process.argv.slice(1))); process.exitCode = 17',
      '--',
      '--check',
      'two words'
    ],
    { encoding: 'utf8', env: { ...process.env, TYPEPORT_BINARY: process.execPath } }
  );

  assert.equal(result.status, 17, result.stderr);
  assert.deepEqual(JSON.parse(result.stdout), ['--check', 'two words']);
});

test('should_report_an_unavailable_binary_override', () => {
  const binary = `${launcher}.missing`;
  const result = spawnSync(process.execPath, [launcher, '--version'], {
    encoding: 'utf8',
    env: { ...process.env, TYPEPORT_BINARY: binary }
  });

  assert.equal(result.status, 1);
  assert(result.stderr.startsWith(`@typeport/cli: ${binary}: `), result.stderr);
  assert.match(result.stderr, /ENOENT/);
});

test('should_restrict_each_optional_binary_to_its_target', () => {
  const cli = JSON.parse(readFileSync(new URL('../package.json', import.meta.url)));

  assert.deepEqual(
    Object.keys(cli.optionalDependencies).sort(),
    platforms.map(({ name }) => `@typeport/cli-${name}`).sort()
  );
  for (const { name, os, cpu, libc } of platforms) {
    const manifest = JSON.parse(readFileSync(new URL(`../../cli-${name}/package.json`, import.meta.url)));
    assert.equal(manifest.name, `@typeport/cli-${name}`);
    assert.equal(manifest.version, cli.version);
    assert.deepEqual(manifest.os, [os], name);
    assert.deepEqual(manifest.cpu, [cpu], name);
    assert.deepEqual(manifest.libc, libc ? [libc] : undefined, name);
    assert.deepEqual(manifest.files, ['bin'], name);
  }
});

// Run the launcher with a simulated host so one machine can exercise all platform packages.
const script = new Script(readFileSync(launcher, 'utf8'), { filename: launcher });
const require = createRequire(import.meta.url);

function launch({ os, cpu, libc }, installed) {
  const result = {};
  const exit = new Error('process.exit');
  const header = libc === 'glibc' ? { glibcVersionRuntime: '2.31' } : {};
  const child = {
    spawnSync(binary) {
      result.binary = binary;
      return { status: 0 };
    }
  };
  const load = (id) => (id === 'node:child_process' ? child : require(id));
  load.resolve = (id) => {
    result.request = id;
    if (!installed) throw new Error('package unavailable');
    return join('node_modules', id);
  };
  const host = {
    platform: os,
    arch: cpu,
    argv: ['node', launcher],
    env: {},
    report: { getReport: () => ({ header }) },
    exit(status) {
      result.status = status;
      throw exit;
    }
  };
  const console = { error: (message) => (result.message = message) };
  assert.throws(
    () => script.runInNewContext({ process: host, require: load, console }),
    (error) => error === exit
  );
  return result;
}

for (const target of platforms) {
  const name = `@typeport/cli-${target.name}`;

  test(`should_launch_the_binary_for_${target.name.replaceAll('-', '_')}`, () => {
    assert.deepEqual(launch(target, true), {
      request: `${name}/package.json`,
      binary: join('node_modules', name, 'bin', target.os === 'win32' ? 'typeport.exe' : 'typeport'),
      status: 0
    });
  });

  test(`should_report_a_missing_${target.name.replaceAll('-', '_')}_package`, () => {
    const result = launch(target, false);
    assert.equal(result.status, 1);
    assert.equal(result.binary, undefined);
    assert(result.message.includes(`the package ${name} isn't installed`), result.message);
  });
}

test('should_distinguish_an_unsupported_platform_from_a_missing_package', () => {
  const result = launch({ os: 'linux', cpu: 's390x', libc: 'glibc' }, false);
  assert.equal(result.status, 1);
  assert.equal(result.binary, undefined);
  assert.match(result.message, /no typeport binary for linux-s390x-gnu/);
  assert.match(result.message, /TYPEPORT_BINARY/);
});
