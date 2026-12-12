import { execFileSync } from 'node:child_process';
import { chmodSync, copyFileSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const npmFolder = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repository = resolve(npmFolder, '../../..');
const platforms = JSON.parse(readFileSync(join(npmFolder, 'platforms.json'), 'utf8'));
const { values } = parseArgs({
  options: {
    out: { type: 'string' },
    binary: { type: 'string', multiple: true, default: [] },
    'only-binaries': { type: 'boolean', default: false }
  }
});

if (!values.out) {
  throw new Error('--out <folder> is required');
}

const out = resolve(values.out);
const version = readFileSync(join(repository, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1];
const binaries = new Map(
  values.binary.map((entry) => {
    const [name, path] = entry.split('=');

    if (!platforms.some((platform) => platform.name === name)) {
      throw new Error(`unknown platform \`${name}\``);
    }

    return [name, resolve(path)];
  })
);

function pack(folder) {
  const output = execFileSync('npm', ['pack', '--json', '--pack-destination', out], {
    cwd: folder,
    encoding: 'utf8',
    shell: process.platform === 'win32'
  });

  return join(out, JSON.parse(output)[0].filename);
}

rmSync(join(out, 'packages'), { recursive: true, force: true });
mkdirSync(join(out, 'packages'), { recursive: true });

const tarballs = [];

for (const platform of platforms.filter((platform) => binaries.has(platform.name))) {
  const folder = join(out, 'packages', `cli-${platform.name}`);
  const binary = platform.os === 'win32' ? 'typeport.exe' : 'typeport';

  mkdirSync(join(folder, 'bin'), { recursive: true });
  copyFileSync(binaries.get(platform.name), join(folder, 'bin', binary));
  chmodSync(join(folder, 'bin', binary), 0o755);
  writeFileSync(
    join(folder, 'package.json'),
    `${JSON.stringify(
      {
        name: `@typeport/cli-${platform.name}`,
        version,
        description: `The typeport binary for ${platform.name}`,
        license: 'MIT',
        repository: { type: 'git', url: 'git+https://github.com/ayecue/typeport.git', directory: 'apps/cli/npm' },
        os: [platform.os],
        cpu: [platform.cpu],
        ...(platform.libc ? { libc: [platform.libc] } : {}),
        files: ['bin'],
        preferUnplugged: true,
        publishConfig: { access: 'public', provenance: true }
      },
      null,
      2
    )}\n`
  );
  tarballs.push(pack(folder));
}

const shim = join(out, 'packages', 'cli');
const manifest = JSON.parse(readFileSync(join(npmFolder, 'cli/package.json'), 'utf8'));

cpSync(join(npmFolder, 'cli'), shim, { recursive: true });
manifest.version = version;
manifest.optionalDependencies = Object.fromEntries(
  platforms
    .filter((platform) => !values['only-binaries'] || binaries.has(platform.name))
    .map((platform) => [`@typeport/cli-${platform.name}`, version])
);
writeFileSync(join(shim, 'package.json'), `${JSON.stringify(manifest, null, 2)}\n`);
tarballs.push(pack(shim));

writeFileSync(join(out, 'tarballs.txt'), `${tarballs.join('\n')}\n`);
console.log(tarballs.join('\n'));
