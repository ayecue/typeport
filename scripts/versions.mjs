import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const BUMPS = ['major', 'minor', 'patch', 'none'];
// The Cargo workspace of the reman worker and its ecosystems; its crates aren't published, but the worker is released
// with each version.
const REMAN_WORKER = 'apps/reman-worker/Cargo.toml';
const WORKSPACE_VERSION = /(\[workspace\.package\][^[]*?^version = ")([^"]+)(")/ms;

function readText(path) {
  return readFileSync(join(repository, path), 'utf8');
}

function getWorkspaceVersion() {
  return readText('Cargo.toml').match(WORKSPACE_VERSION)[2];
}

function listTrackedFiles(pattern) {
  return execFileSync('git', ['ls-files', pattern], { cwd: repository, encoding: 'utf8' }).split('\n').filter(Boolean);
}

function listCrates() {
  const metadata = JSON.parse(
    execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--offline'], {
      cwd: repository,
      encoding: 'utf8',
      maxBuffer: 64 * 1024 * 1024
    })
  );

  return metadata.packages.map((crate) => ({
    name: crate.name,
    version: crate.version,
    isPublishable: crate.publish === null,
    manifest: relative(repository, crate.manifest_path)
  }));
}

function listNpmPackages() {
  return listTrackedFiles('*package.json')
    .filter((path) => path !== 'package.json')
    .map((path) => ({ path, manifest: JSON.parse(readText(path)) }))
    .filter(({ manifest }) => !manifest.private);
}

function listDotnetProjects() {
  return listTrackedFiles('*.csproj').map((path) => ({
    path,
    id: readText(path).match(/<PackageId>([^<]+)<\/PackageId>/)?.[1] ?? path.split('/').pop().replace('.csproj', '')
  }));
}

// The root Directory.Build.props and those of the .NET projects that set their own version.
function listVersionProps() {
  return listTrackedFiles('*Directory.Build.props').filter((path) => /<Version>[^<]+<\/Version>/.test(readText(path)));
}

function listVersionReferences() {
  const references = [];
  const cargo = readText('Cargo.toml');

  for (const match of cargo.matchAll(/^([a-z0-9-]+) = \{ version = "([^"]+)", path = /gm)) {
    references.push({ location: `Cargo.toml: workspace dependency ${match[1]}`, version: match[2] });
  }

  for (const crate of listCrates().filter((crate) => crate.isPublishable)) {
    references.push({ location: `${crate.manifest}: ${crate.name}`, version: crate.version });
  }

  for (const { path, manifest } of listNpmPackages()) {
    references.push({ location: `${path}: ${manifest.name}`, version: manifest.version });
  }

  references.push({
    location: `${REMAN_WORKER}: workspace version`,
    version: readText(REMAN_WORKER).match(WORKSPACE_VERSION)[2]
  });

  for (const path of listVersionProps()) {
    references.push({
      location: `${path}: Version`,
      version: readText(path).match(/<Version>([^<]+)<\/Version>/)[1]
    });
  }

  for (const { path } of listDotnetProjects()) {
    const version = readText(path).match(/<Version>([^<]+)<\/Version>/)?.[1];

    if (version) {
      references.push({ location: `${path}: Version`, version });
    }
  }

  return references;
}

function listChangeProblems() {
  const projects = new Set([
    ...listCrates().map((crate) => `rs/${crate.name}`),
    ...listNpmPackages().map(({ manifest }) => `ts/${manifest.name}`),
    ...listDotnetProjects().map(({ id }) => `dotnet/${id}`),
    ...readdirSync(join(repository, 'libs/duplex/fixtures'), { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => `duplex/${entry.name}`),
    'duplex/core'
  ]);
  const problems = [];

  for (const path of listTrackedFiles('.changes/*/*.md')) {
    const front = readText(path).match(/^---\n([\s\S]*?)\n---\n/);

    if (!front) {
      problems.push(`${path}: no front matter`);
      continue;
    }

    for (const line of front[1].split('\n')) {
      const [project, bump] = line.split(':').map((part) => part.trim());

      if (!projects.has(project)) {
        problems.push(`${path}: unknown project \`${project}\``);
      }

      if (!BUMPS.includes(bump)) {
        problems.push(`${path}: \`${project}\` has the bump \`${bump}\`; the bumps are ${BUMPS.join(', ')}`);
      }
    }
  }

  return problems;
}

function check() {
  const version = getWorkspaceVersion();
  const problems = [
    ...listVersionReferences()
      .filter((reference) => reference.version !== version)
      .map((reference) => `${reference.location} is ${reference.version}, the workspace version is ${version}`),
    ...listChangeProblems()
  ];

  for (const problem of problems) {
    console.error(problem);
  }

  if (problems.length > 0) {
    console.error(`run \`node scripts/versions.mjs set ${version}\` for the versions`);
    process.exit(1);
  }

  console.log(`every package is ${version}`);
}

function set(version) {
  if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) {
    throw new Error(`\`${version}\` isn't a version`);
  }

  const cargo = readText('Cargo.toml')
    .replace(WORKSPACE_VERSION, `$1${version}$3`)
    .replace(/^([a-z0-9-]+ = \{ version = ")[^"]+(", path = )/gm, `$1${version}$2`);

  writeFileSync(join(repository, 'Cargo.toml'), cargo);

  for (const { path, manifest } of listNpmPackages()) {
    manifest.version = version;
    writeFileSync(join(repository, path), `${JSON.stringify(manifest, null, 2)}\n`);
  }

  for (const path of listVersionProps()) {
    writeFileSync(
      join(repository, path),
      readText(path).replace(/<Version>[^<]+<\/Version>/, `<Version>${version}</Version>`)
    );
  }

  writeFileSync(join(repository, REMAN_WORKER), readText(REMAN_WORKER).replace(WORKSPACE_VERSION, `$1${version}$3`));
  execFileSync('cargo', ['update', '--workspace', '--offline'], { cwd: repository, stdio: 'inherit' });
  execFileSync('cargo', ['update', '--workspace', '--offline', '--manifest-path', REMAN_WORKER], {
    cwd: repository,
    stdio: 'inherit'
  });
  console.log(`every package is ${version}`);
}

const [command, argument] = process.argv.slice(2);

if (command === 'check') {
  check();
} else if (command === 'set' && argument) {
  set(argument);
} else {
  console.error('usage: node scripts/versions.mjs check | set <version>');
  process.exit(2);
}
