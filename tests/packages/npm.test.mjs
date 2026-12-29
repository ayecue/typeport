import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { before, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { SpanKind } from '@opentelemetry/api';
import { InMemorySpanExporter, SimpleSpanProcessor, TracerProvider } from '@opentelemetry/sdk-trace';

import { checkTarballs } from '../../scripts/package-files.mjs';
import { copyProtocol, copySchemas, createWorkspace, platform, repository, run } from './support.mjs';

const { folder, feed } = createWorkspace('npm');
const tsc = join(repository, 'node_modules/typescript/bin/tsc');
const sample = join(folder, 'sample');
const runtimes = ['typedef-core', 'typecast-core', 'typecast-binary', 'typecast-json'];
const archives = checkTarballs(
  readdirSync(feed)
    .filter((file) => file.endsWith('.tgz'))
    .map((file) => join(feed, file))
);

function install(project, dependencies) {
  const files = ['cli', `cli-${platform.name}`, ...dependencies].map((name) => {
    const file = archives.get(`@typeport/${name}`);
    assert(file, `missing @typeport/${name}`);
    return file;
  });
  if (dependencies.includes('duplex-opentelemetry')) {
    files.push(join(repository, 'node_modules/@opentelemetry/api'));
  }
  copyFileSync(join(folder, 'package.json'), join(project, 'package.json'));
  copyFileSync(join(folder, 'tsconfig.json'), join(project, 'tsconfig.json'));
  run(
    project,
    'npm',
    'install',
    '--no-audit',
    '--no-fund',
    '--offline',
    '--install-links',
    '--strict-peer-deps',
    ...files
  );
}

function generate(project, ...args) {
  const cli = 'node_modules/@typeport/cli/bin/typeport.js';
  run(project, process.execPath, cli, 'generate', ...args);
  run(project, process.execPath, cli, 'generate', ...args, '--check');
  run(project, process.execPath, tsc, '-p', '.');
}

before(() => {
  process.env.npm_config_cache = join(folder, 'cache');
  copySchemas(sample);
  install(sample, runtimes);
  generate(sample);
});

test('should round trip binary and JSON with the installed CLI', () => {
  run(sample, process.execPath, 'dist/main.js');
});

test('should identify the missing platform package', () => {
  const path = join(sample, `node_modules/@typeport/cli-${platform.name}`);
  renameSync(path, `${path}.moved`);
  try {
    assert.throws(
      () => run(sample, process.execPath, 'node_modules/@typeport/cli/bin/typeport.js', '--version'),
      new RegExp(`@typeport/cli-${platform.name} isn't installed`)
    );
  } finally {
    renameSync(`${path}.moved`, path);
  }
});

test('should reject a missing marker in declarations and at runtime', () => {
  const paths = ['index.js', 'index.d.ts'].map((file) =>
    join(sample, 'node_modules/@typeport/typecast-json/dist', file)
  );
  const originals = paths.map((path) => readFileSync(path, 'utf8'));
  try {
    paths.forEach((path, i) => writeFileSync(path, originals[i].replace(/^.*GENERATED_CODE_0_1.*$/gm, '')));
    assert.throws(() => run(sample, process.execPath, tsc, '-p', '.'), { stdout: /GENERATED_CODE_0_1/ });
    assert.throws(() => run(sample, process.execPath, 'dist/generated/gauge.js'), /GENERATED_CODE_0_1/);
  } finally {
    paths.forEach((path, i) => writeFileSync(path, originals[i]));
  }
});

test('should exchange a request between independently installed roles', { timeout: 30000 }, async () => {
  const roles = [];
  for (const role of ['client', 'provider']) {
    const project = join(folder, role);
    mkdirSync(join(project, 'src'), { recursive: true });
    copyFileSync(join(folder, `${role}.ts`), join(project, 'src/main.ts'));
    copyProtocol(project, 'calculator');
    install(project, [
      ...runtimes,
      'typecast-stream',
      'emitter',
      'handle-error',
      'duplex-core',
      'duplex-transport',
      'duplex-channel',
      'duplex-strategy',
      'duplex-strategy-batch',
      'duplex-local-messaging',
      'duplex-transport-worker',
      'duplex-event-log',
      'duplex-metrics-channel',
      'duplex-metrics-transport',
      'duplex-opentelemetry',
      `duplex-${role}`,
      `duplex-${role}-driver-worker`,
      `duplex-${role}-strategy`,
      `duplex-${role}-strategy-batch`
    ]);
    const peer = role === 'client' ? 'provider' : 'client';
    const { packages } = JSON.parse(readFileSync(join(project, 'package-lock.json'), 'utf8'));
    assert('node_modules/@typeport/duplex-opentelemetry' in packages);
    const peerPackage = new RegExp(`node_modules/@typeport/duplex-${peer}(?:-|$)`);
    assert(!Object.keys(packages).some((name) => peerPackage.test(name)), `unexpected ${peer} dependency`);
    generate(project, 'ts', 'protocols/calculator', '--role', role, '--major', '1', '--out', 'src');
    roles.push(await import(pathToFileURL(join(project, 'dist/main.js'))));
  }
  const { port1, port2 } = new MessageChannel();
  const server = roles[1].listen(port2);
  const exporter = new InMemorySpanExporter();
  const traces = new TracerProvider({ spanProcessors: [new SimpleSpanProcessor({ exporter })] });
  try {
    assert.equal(await roles[0].add(port1, traces), 42n);
    const spans = exporter.getFinishedSpans();
    assert.equal(spans.length, 1);
    assert.equal(spans[0].name, 'typeport.duplex.request');
    assert.equal(spans[0].kind, SpanKind.CLIENT);
    assert.deepEqual(spans[0].attributes, { 'rpc.method': 'Add' });
  } finally {
    server.dispose();
    port1.close();
    port2.close();
    await traces.shutdown();
  }
});
