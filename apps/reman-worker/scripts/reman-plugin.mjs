import { createHash } from 'node:crypto';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';

const PLUGIN_NAME = 'typeport';
const WORKER_BINARY = 'reman-typeport-worker';
const ECOSYSTEMS = ['schema', 'duplex'];

const { values: options } = parseArgs({
  options: {
    version: { type: 'string' },
    'base-url': { type: 'string' },
    out: { type: 'string' },
    binary: { type: 'string', multiple: true }
  }
});

for (const option of ['version', 'base-url', 'out', 'binary']) {
  if (options[option] === undefined) {
    throw new Error(`--${option} is required`);
  }
}

if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(options.version)) {
  throw new Error(`--version ${options.version} is not a semver version`);
}

const baseUrl = options['base-url'].replace(/\/+$/, '');
const binaries = {};

mkdirSync(options.out, { recursive: true });

for (const binaryArgument of options.binary) {
  const separatorIndex = binaryArgument.indexOf('=');

  if (separatorIndex <= 0) {
    throw new Error(`--binary ${binaryArgument} is not <target>=<path>`);
  }

  const target = binaryArgument.slice(0, separatorIndex);
  const binaryPath = binaryArgument.slice(separatorIndex + 1);
  const assetName = `${WORKER_BINARY}-${target}${target.includes('windows') ? '.exe' : ''}`;

  copyFileSync(binaryPath, join(options.out, assetName));
  binaries[target] = {
    url: `${baseUrl}/${assetName}`,
    sha256: createHash('sha256').update(readFileSync(binaryPath)).digest('hex')
  };
}

const manifest = {
  // reman's `plugins update` consumes manifest format 1 (docs/distribution.md).
  format: 1,
  name: PLUGIN_NAME,
  version: options.version,
  ecosystems: ECOSYSTEMS,
  'package-managers': [],
  binaries: Object.fromEntries(
    Object.entries(binaries).sort(([leftTarget], [rightTarget]) => leftTarget.localeCompare(rightTarget))
  )
};

writeFileSync(join(options.out, 'reman-plugin.json'), `${JSON.stringify(manifest, null, 2)}\n`);
console.log(
  `${join(options.out, 'reman-plugin.json')}: ${PLUGIN_NAME} ${options.version}, ${Object.keys(binaries).join(', ')}`
);
