import { execFileSync } from 'node:child_process';
import {
  chmodSync,
  copyFileSync,
  existsSync,
  globSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const shell = process.platform === 'win32';

/**
 * `reman release publish --packages` publishes the npm packages and the NuGet package with the typeport binaries;
 * reman packs the other packages itself.
 */
class PackageFolder {
  static PLATFORMS = JSON.parse(readFileSync(join(repository, 'apps/cli/npm/platforms.json'), 'utf8'));

  constructor(path, binaries) {
    this.path = path;
    this.binaries = binaries;
    this.scratch = mkdtempSync(join(tmpdir(), 'typeport-pack-'));
    mkdirSync(path, { recursive: true });
  }

  run(command, args, cwd = repository, env = process.env) {
    execFileSync(command, args, { cwd, env, stdio: ['ignore', 'inherit', 'inherit'], shell });
  }

  packPrebuilt() {
    if (this.binaries.length === 0) {
      throw new Error('the packages with the typeport binaries need at least one --binary <platform>=<path>');
    }

    this.packPlatforms();
    this.packTools();
  }

  packPackages(target) {
    if (!target) this.packCrates();
    if (!target || target === 'npm') {
      this.packNpmRuntimes();
      this.run('pnpm', ['pack', '--pack-destination', this.path], join(repository, 'apps/cli/npm/cli'));
      this.packPlatforms();
    }
    if (!target || target === 'nuget') {
      this.packNugetRuntimes();
      this.packTools();
    }
  }

  /** `cargo package` verifies the crates in a target folder of its own, against freshly unpacked sources. */
  packCrates() {
    const metadata = JSON.parse(
      execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], {
        cwd: repository,
        encoding: 'utf8',
        shell,
        maxBuffer: 64 * 1024 * 1024
      })
    );
    const privateCrates = metadata.packages.filter((crate) => crate.publish !== null).map((crate) => crate.name);
    const registrySources = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'registry', 'src');
    const crateFolders = new Set(metadata.packages.map((crate) => `${crate.name}-${crate.version}`));
    const target = join(this.scratch, 'cargo-target');

    if (existsSync(registrySources)) {
      for (const registry of readdirSync(registrySources).filter((name) => name.startsWith('-'))) {
        for (const folder of readdirSync(join(registrySources, registry)).filter((name) => crateFolders.has(name))) {
          rmSync(join(registrySources, registry, folder), { recursive: true, force: true });
        }
      }
    }

    this.run(
      'cargo',
      ['package', '--workspace', '--locked', ...privateCrates.flatMap((name) => ['--exclude', name])],
      repository,
      { ...process.env, CARGO_TARGET_DIR: target }
    );

    for (const file of readdirSync(join(target, 'package')).filter((name) => name.endsWith('.crate'))) {
      copyFileSync(join(target, 'package', file), join(this.path, file));
    }
  }

  packNpmRuntimes() {
    const publicPackages = globSync('libs/*/ts/*/package.json', { cwd: repository })
      .map((file) => ({
        folder: dirname(file),
        manifest: JSON.parse(readFileSync(join(repository, file), 'utf8'))
      }))
      .filter(({ manifest }) => manifest.private !== true);

    // tsc leaves output for moved and deleted modules in the directory pnpm packs.
    for (const { folder } of publicPackages) {
      rmSync(join(repository, folder, 'dist'), { recursive: true, force: true });
    }

    const filters = publicPackages.flatMap(({ manifest }) => ['--filter', manifest.name]);

    this.run('pnpm', [...filters, 'build']);
    this.run('pnpm', [...filters, 'exec', 'pnpm', 'pack', '--pack-destination', this.path]);
  }

  packNugetRuntimes() {
    const output = join(this.scratch, 'nuget');

    this.run('dotnet', ['pack', 'Typeport.slnx', '-c', 'Release', '-o', output]);

    for (const file of readdirSync(output).filter((name) => name.endsWith('.nupkg'))) {
      if (!file.startsWith('Typeport.Tools.')) {
        copyFileSync(join(output, file), join(this.path, file));
      }
    }
  }

  packPlatforms() {
    for (const [platform, binary] of this.binaries) {
      const folder = join(repository, 'apps/cli/npm', `cli-${platform.name}`);
      const packageBinary = join(folder, 'bin', platform.os === 'win32' ? 'typeport.exe' : 'typeport');

      mkdirSync(dirname(packageBinary), { recursive: true });
      copyFileSync(binary, packageBinary);
      chmodSync(packageBinary, 0o755);

      try {
        // npm preserves the binary's executable mode, which pnpm resets for files outside `bin`.
        this.run('npm', ['pack', '--pack-destination', this.path], folder);
      } finally {
        rmSync(join(folder, 'bin'), { recursive: true, force: true });
      }
    }
  }

  /** `Typeport.Tools` carries each binary in `tools/<rid>/`. */
  packTools() {
    const tools = join(this.scratch, 'tools');

    for (const [platform, binary] of this.binaries) {
      const packageBinary = join(tools, platform.rid, platform.os === 'win32' ? 'typeport.exe' : 'typeport');

      mkdirSync(dirname(packageBinary), { recursive: true });
      copyFileSync(binary, packageBinary);
      chmodSync(packageBinary, 0o755);
    }

    this.run('dotnet', [
      'pack',
      'apps/cli/nuget/Typeport.Tools.csproj',
      '-c',
      'Release',
      `-p:TypeportBinaries=${tools}`,
      '-o',
      this.path
    ]);
  }

  removeScratch() {
    rmSync(this.scratch, { recursive: true, force: true });
  }

  static readBinaries(binaryArguments) {
    return binaryArguments.map((binaryArgument) => {
      const [platformName, binaryPath] = binaryArgument.split('=');
      const platform = PackageFolder.PLATFORMS.find((platform) => platform.name === platformName);

      if (!platform || !binaryPath) {
        throw new Error(
          `--binary ${binaryArgument} isn't <platform>=<path> with a platform of ${PackageFolder.PLATFORMS.map((platform) => platform.name).join(', ')}`
        );
      }

      return [platform, resolve(binaryPath)];
    });
  }
}

const { values: options } = parseArgs({
  options: {
    out: { type: 'string' },
    only: { type: 'string' },
    binary: { type: 'string', multiple: true, default: [] },
    prebuilt: { type: 'boolean', default: false }
  }
});

if (
  !options.out ||
  !options.binary.length ||
  (options.only && (options.prebuilt || !['npm', 'nuget'].includes(options.only)))
) {
  throw new Error(
    'usage: node scripts/pack.mjs --out <folder> --binary <platform>=<path>... [--prebuilt | --only npm|nuget]'
  );
}

const packageFolder = new PackageFolder(resolve(options.out), PackageFolder.readBinaries(options.binary));

try {
  if (options.prebuilt) {
    packageFolder.packPrebuilt();
  } else {
    packageFolder.packPackages(options.only);
  }
} finally {
  packageFolder.removeScratch();
}

console.log(readdirSync(packageFolder.path).join('\n'));
