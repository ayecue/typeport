import { execFileSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { after } from 'node:test';

export const repository = resolve(import.meta.dirname, '../..');
export const version = readFileSync(join(repository, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1];
const packages = process.env.TYPEPORT_PACKAGES;
const platforms = JSON.parse(readFileSync(join(repository, 'apps/cli/npm/platforms.json')));
const linux = process.platform === 'linux';
const libc = linux && (process.report.getReport().header.glibcVersionRuntime ? 'gnu' : 'musl');
export const platform = platforms.find(
  ({ name }) => name === [process.platform, process.arch, libc].filter(Boolean).join('-')
);

export function run(cwd, command, ...args) {
  return execFileSync(command, args, {
    cwd,
    stdio: 'pipe',
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    shell: process.platform === 'win32' && /(?:^pnpm$|^npm$|\.cmd$)/.test(command)
  });
}

export function buildCli() {
  run(repository, 'cargo', 'build', '--locked', '--quiet', '--profile', 'dist', '-p', 'typeport-cli');
  return join(repository, 'target/dist', process.platform === 'win32' ? 'typeport.exe' : 'typeport');
}

export function createWorkspace(name) {
  const root = process.env.TYPEPORT_TEST_ROOT;
  const folder = root ? join(root, name) : mkdtempSync(join(tmpdir(), `typeport-${name}-`));
  if (!root) after(() => rmSync(folder, { recursive: true, force: true }));
  console.log(`testing in ${folder}`);
  cpSync(join(import.meta.dirname, name), folder, { recursive: true });
  if (name === 'cargo') return { folder, feed: packages };
  const feed = packages ?? join(folder, 'packages');
  if (!packages) {
    run(
      repository,
      process.execPath,
      'scripts/pack.mjs',
      '--out',
      feed,
      '--only',
      name,
      '--binary',
      `${platform.name}=${buildCli()}`
    );
  }
  return { folder, feed };
}

export function copySchemas(project) {
  for (const name of ['gauge', 'ruler']) {
    cpSync(join(repository, 'tests/typedef/fixtures', name), join(project, 'schemas', name), { recursive: true });
  }
}

export function copyProtocol(project, name) {
  cpSync(join(repository, 'tests/duplex/fixtures', name), join(project, 'protocols', name), { recursive: true });
}
