import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';

import { buildCli, platform, repository } from './support.mjs';

const { values } = parseArgs({ options: { packages: { type: 'string' }, retain: { type: 'boolean' } } });
const root = mkdtempSync(join(tmpdir(), 'typeport-packages-'));
const packages = values.packages ? resolve(values.packages) : join(root, 'packages');
const tests = ['cargo', 'npm', 'nuget'].map((name) => join(import.meta.dirname, `${name}.test.mjs`));

console.log(`testing in ${root}`);
try {
  if (!values.packages) {
    const args = ['scripts/pack.mjs', '--out', packages, '--binary', `${platform.name}=${buildCli()}`];
    execFileSync(process.execPath, args, { cwd: repository, stdio: 'inherit' });
  }
  execFileSync(process.execPath, ['--test', ...tests], {
    cwd: repository,
    env: { ...process.env, TYPEPORT_TEST_ROOT: root, TYPEPORT_PACKAGES: packages },
    stdio: 'inherit'
  });
} finally {
  if (!values.retain) rmSync(root, { recursive: true, force: true });
}
