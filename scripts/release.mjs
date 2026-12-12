import { execFileSync, spawn, spawnSync } from 'node:child_process';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { setTimeout } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const shell = process.platform === 'win32';
const RETRY_MARGIN_MS = 5000;

function runCommand(command, args, cwd = repository, env = process.env) {
  execFileSync(command, args, { cwd, env, stdio: ['ignore', 'inherit', 'inherit'], shell });
}

function readCommandOutput(command, args, cwd = repository) {
  return execFileSync(command, args, { cwd, encoding: 'utf8', shell, maxBuffer: 64 * 1024 * 1024 });
}

function readCargoMetadata() {
  return JSON.parse(readCommandOutput('cargo', ['metadata', '--no-deps', '--format-version', '1']));
}

function listCrates() {
  return readCargoMetadata().packages.map((crate) => ({
    name: crate.name,
    version: crate.version,
    isPublishable: crate.publish === null
  }));
}

function listNpmPackageFolders() {
  return readCommandOutput('git', ['ls-files', '*package.json'])
    .split('\n')
    .filter((path) => path && path !== 'package.json' && !path.startsWith('apps/cli/'))
    .filter((path) => !JSON.parse(readFileSync(join(repository, path), 'utf8')).private)
    .map((path) => dirname(join(repository, path)));
}

function readTarballManifest(tarball) {
  return JSON.parse(readCommandOutput('tar', ['-xzOf', tarball, 'package/package.json']));
}

// `--prefer-online` revalidates npm's cache, which can still lack a version published moments before.
function hasNpmVersion(name, version) {
  return (
    spawnSync('npm', ['view', `${name}@${version}`, 'version', '--prefer-online'], {
      encoding: 'utf8',
      shell
    }).stdout.trim() === version
  );
}

// npm lookups can omit a version immediately after publication; publishing that version again fails with E409.
export function isDuplicateVersionConflict(stderr, version) {
  const errorOutput = stderr.replace(/\s+/g, ' ');
  const conflictPattern = new RegExp(
    `Cannot publish over previously (published|staged) version "${RegExp.escape(version)}"`
  );

  return errorOutput.includes('E409') && conflictPattern.test(errorOutput);
}

function publishNpmTarball(tarball, manifest, npmOptions, env = process.env) {
  const publishResult = spawnSync('npm', ['publish', tarball, ...npmOptions], {
    cwd: repository,
    env,
    encoding: 'utf8',
    stdio: ['ignore', 'inherit', 'pipe'],
    shell
  });

  process.stderr.write(publishResult.stderr ?? '');

  if (publishResult.status === 0) {
    return;
  }

  if (isDuplicateVersionConflict(publishResult.stderr ?? '', manifest.version)) {
    console.log(`npm has ${manifest.name}@${manifest.version} already`);
    return;
  }

  throw new Error(
    `npm publish of ${manifest.name}@${manifest.version} failed with exit status ${publishResult.status}`
  );
}

async function hasCrateVersion(name, version) {
  const prefix =
    name.length <= 2 ? name.length : name.length === 3 ? `3/${name[0]}` : `${name.slice(0, 2)}/${name.slice(2, 4)}`;
  const response = await fetch(`https://index.crates.io/${prefix}/${name}`);

  if (response.status === 404) {
    return false;
  }

  if (!response.ok) {
    throw new Error(`the crates.io index request for ${name} failed with HTTP ${response.status}`);
  }

  return (await response.text())
    .split('\n')
    .filter(Boolean)
    .some((line) => JSON.parse(line).vers === version);
}

// `cargo package` verifies each crate against the others through a local registry, which Cargo unpacks into
// `$CARGO_HOME/registry/src/-<hash>` and never refreshes for the same version. It also reuses a registry crate's build
// for the same version, so the verification builds in a target folder of its own.
function removeUnpackedCrates() {
  const sources = join(process.env.CARGO_HOME ?? join(homedir(), '.cargo'), 'registry', 'src');

  if (!existsSync(sources)) {
    return;
  }

  const folders = new Set(listCrates().map((crate) => `${crate.name}-${crate.version}`));

  for (const registry of readdirSync(sources).filter((name) => name.startsWith('-'))) {
    for (const folder of readdirSync(join(sources, registry)).filter((name) => folders.has(name))) {
      rmSync(join(sources, registry, folder), { recursive: true, force: true });
    }
  }
}

function packPackages(outputFolder) {
  rmSync(outputFolder, { recursive: true, force: true });

  const crates = join(outputFolder, 'crates');
  const nonPublishableCrates = listCrates().filter((crate) => !crate.isPublishable);

  const target = join(outputFolder, 'cargo-target');
  const packageOutput = join(target, 'package');

  mkdirSync(crates, { recursive: true });
  removeUnpackedCrates();
  runCommand(
    'cargo',
    ['package', '--workspace', '--locked', ...nonPublishableCrates.flatMap((crate) => ['--exclude', crate.name])],
    repository,
    { ...process.env, CARGO_TARGET_DIR: target }
  );
  for (const file of readdirSync(packageOutput).filter((name) => name.endsWith('.crate'))) {
    copyFileSync(join(packageOutput, file), join(crates, file));
  }

  const npm = join(outputFolder, 'npm');

  mkdirSync(npm, { recursive: true });
  runCommand('pnpm', ['-r', 'build']);
  for (const folder of listNpmPackageFolders()) {
    runCommand('pnpm', ['pack', '--pack-destination', npm], folder);
  }

  runCommand('dotnet', [
    'pack',
    'Typeport.slnx',
    '-c',
    'Release',
    '-o',
    join(outputFolder, 'nuget'),
    '-p:ContinuousIntegrationBuild=true'
  ]);
}

export async function listAbsentCrates(crates, hasVersion) {
  const absentCrates = [];

  for (const crate of crates.filter((crate) => crate.isPublishable)) {
    if (!(await hasVersion(crate.name, crate.version))) {
      absentCrates.push(crate.name);
    }
  }

  return absentCrates;
}

async function listCratesToPublish() {
  for (const name of await listAbsentCrates(listCrates(), hasCrateVersion)) {
    console.log(name);
  }
}

// crates.io accepts a burst of new crates and of new versions of existing crates, then one per period
// (https://crates.io/docs/rate-limits); past either, `cargo publish` stops with `429 Too Many Requests … Please try
// again after <RFC 1123 date> GMT`.
export function parseRetryTime(stderr) {
  const match = /429 Too Many Requests[\s\S]*?try again after (\w{3}, \d{1,2} \w{3} \d{4} \d{2}:\d{2}:\d{2} GMT)/.exec(
    stderr.replace(/\s+/g, ' ')
  );
  const retryTime = match ? Date.parse(match[1]) : NaN;

  return Number.isNaN(retryTime) ? undefined : new Date(retryTime);
}

export function describeRateLimit(stderr) {
  const errorOutput = stderr.replace(/\s+/g, ' ');

  if (errorOutput.includes('too many new crates')) {
    return 'crates.io limits new crates';
  }

  if (errorOutput.includes('too many updates to existing crates')) {
    return 'crates.io limits updates to existing crates';
  }

  return 'crates.io limits publishing';
}

function runCargoPublish(args, env) {
  return new Promise((resolvePublish, rejectPublish) => {
    const child = spawn('cargo', args, { cwd: repository, env, stdio: ['ignore', 'inherit', 'pipe'], shell });
    let stderr = '';

    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (chunk) => {
      process.stderr.write(chunk);
      stderr += chunk;
    });
    child.on('error', rejectPublish);
    child.on('close', (status) => resolvePublish({ status, stderr }));
  });
}

// `cargo publish` verification requires fresh registry sources and build output for the same version.
async function publishCrates(cratesToPublish, token) {
  const target = join(repository, 'target', 'publish');
  const env = { ...process.env, CARGO_REGISTRY_TOKEN: token, CARGO_TARGET_DIR: target };
  let absentCrates = cratesToPublish;

  removeUnpackedCrates();
  rmSync(target, { recursive: true, force: true });

  while (absentCrates.length > 0) {
    const { status, stderr } = await runCargoPublish(
      ['publish', '--locked', ...absentCrates.flatMap((name) => ['--package', name])],
      env
    );

    if (status === 0) {
      return;
    }

    const retryTime = parseRetryTime(stderr);

    if (!retryTime) {
      throw new Error(`cargo publish failed with exit status ${status}`);
    }

    absentCrates = await listAbsentCrates(listCrates(), hasCrateVersion);
    console.log(
      `${describeRateLimit(stderr)}: waiting until ${retryTime.toISOString()} to publish the ${absentCrates.length} crates it lacks`
    );
    await setTimeout(Math.max(0, retryTime.getTime() - Date.now()) + RETRY_MARGIN_MS);
  }
}

function orderNpmPackages(packageFolder) {
  const packages = readdirSync(packageFolder)
    .filter((name) => name.endsWith('.tgz'))
    .map((name) => ({
      tarball: join(packageFolder, name),
      manifest: readTarballManifest(join(packageFolder, name))
    }));
  const packageNames = new Set(packages.map(({ manifest }) => manifest.name));
  const publishOrder = packages.filter(({ manifest }) => manifest.name.startsWith('@typeport/cli-'));
  let runtimes = packages.filter(({ manifest }) => !manifest.name.startsWith('@typeport/cli'));

  while (runtimes.length > 0) {
    const packageNamesInPublishOrder = new Set(publishOrder.map(({ manifest }) => manifest.name));
    const nextPackages = runtimes.filter(({ manifest }) =>
      Object.keys(manifest.dependencies ?? {}).every(
        (name) => !packageNames.has(name) || packageNamesInPublishOrder.has(name)
      )
    );

    if (nextPackages.length === 0) {
      throw new Error(`the packages ${runtimes.map(({ manifest }) => manifest.name).join(', ')} depend on each other`);
    }

    publishOrder.push(...nextPackages);
    runtimes = runtimes.filter((runtime) => !nextPackages.includes(runtime));
  }

  publishOrder.push(...packages.filter(({ manifest }) => manifest.name === '@typeport/cli'));

  return publishOrder;
}

// A partially published release still has the dependencies of every published package.
export function orderByDependencies(packages) {
  const packageNames = new Set(packages.map(({ name }) => name));
  const publishOrder = [];
  let remainingPackages = packages;

  while (remainingPackages.length > 0) {
    const orderedPackageNames = new Set(publishOrder.map(({ name }) => name));
    const nextPackages = remainingPackages.filter(({ dependencies }) =>
      dependencies.every((name) => !packageNames.has(name) || orderedPackageNames.has(name))
    );

    if (nextPackages.length === 0) {
      throw new Error(`the packages ${remainingPackages.map(({ name }) => name).join(', ')} depend on each other`);
    }

    publishOrder.push(...nextPackages);
    remainingPackages = remainingPackages.filter((remainingPackage) => !nextPackages.includes(remainingPackage));
  }

  return publishOrder;
}

function readNuspec(packagePath) {
  const nuspec = readCommandOutput('unzip', ['-p', packagePath, '*.nuspec']);

  return {
    name: /<id>([^<]+)<\/id>/.exec(nuspec)[1],
    dependencies: [...nuspec.matchAll(/<dependency id="([^"]+)"/g)].map((match) => match[1]),
    packagePath
  };
}

function orderNugetPackages(packagePaths) {
  return orderByDependencies(packagePaths.map(readNuspec)).map(({ packagePath }) => packagePath);
}

function listNugetPublishOrder(packageFolder) {
  const packagePaths = readdirSync(packageFolder)
    .filter((name) => name.endsWith('.nupkg'))
    .map((name) => join(packageFolder, name));

  for (const packagePath of orderNugetPackages(packagePaths)) {
    console.log(packagePath);
  }
}

function listNpmPublishOrder(packageFolder) {
  for (const { tarball, manifest } of orderNpmPackages(packageFolder)) {
    if (!hasNpmVersion(manifest.name, manifest.version)) {
      console.log(tarball);
    }
  }
}

// Token values are passed through environment variables or HTTP headers and are never printed.
const TOKENS = [
  { name: 'CARGO_REGISTRY_TOKEN', purpose: 'crates.io', step: 'crates' },
  { name: 'NPM_TOKEN', purpose: 'npm', step: 'npm' },
  { name: 'NUGET_API_KEY', purpose: 'NuGet', step: 'nuget' },
  { name: 'GITHUB_TOKEN', purpose: 'the GitHub release', step: 'github' }
];
const GITHUB_REPOSITORY = 'ayecue/typeport';

// `NAME=value` accepts an optional `export` prefix and quoted values; `#` starts a comment line. Errors identify the
// line, not its value.
function parseEnvFile(contents) {
  const variables = new Map();

  contents.split(/\r?\n/).forEach((line, index) => {
    const content = line.trim();

    if (content === '' || content.startsWith('#')) {
      return;
    }

    const match = /^(?:export\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.*)$/.exec(content);

    if (!match) {
      throw new Error(`line ${index + 1} of the env file is not \`NAME=value\``);
    }

    const quoteMatch = /^(["'])(.*)\1$/.exec(match[2]);

    variables.set(match[1], quoteMatch ? quoteMatch[2] : match[2]);
  });

  return variables;
}

function readTokens(envFile, steps) {
  const envFileStatus = spawnSync('git', ['ls-files', '--error-unmatch', basename(envFile)], {
    cwd: dirname(envFile),
    stdio: 'ignore',
    shell
  });

  if (envFileStatus.status === 0) {
    throw new Error(
      `${envFile} is tracked by git, but it carries tokens: \`git rm --cached ${basename(envFile)}\`, and name it in .gitignore`
    );
  }

  const envVariables = existsSync(envFile) ? parseEnvFile(readFileSync(envFile, 'utf8')) : new Map();
  const tokens = {};

  const stepTokens = TOKENS.filter(({ step }) => steps.has(step));

  for (const { name } of stepTokens) {
    const value = envVariables.get(name) || process.env[name];

    if (value) {
      tokens[name] = value;
    }
  }

  const tokensWithoutValues = stepTokens.filter(({ name }) => !tokens[name]);

  if (tokensWithoutValues.length > 0) {
    throw new Error(
      `publishing needs ${tokensWithoutValues.map(({ name, purpose }) => `${name} (${purpose})`).join(', ')}, which are unset in ${envFile} and the environment`
    );
  }

  return tokens;
}

function readPlatforms() {
  return JSON.parse(readFileSync(join(repository, 'apps/cli/npm/platforms.json'), 'utf8'));
}

// `gh run download <run> --dir <folder>` produces this artifact layout.
function readArtifacts(artifactFolder) {
  const listArtifactFiles = (folderName, extension) =>
    existsSync(join(artifactFolder, folderName))
      ? readdirSync(join(artifactFolder, folderName))
          .filter((fileName) => fileName.endsWith(extension))
          .map((fileName) => join(artifactFolder, folderName, fileName))
      : [];
  const absentArtifacts = [];
  const binaries = readPlatforms().map((platform) => {
    const binaryFolder = join(artifactFolder, `binary-${platform.name}`);
    const binaryName = existsSync(binaryFolder)
      ? readdirSync(binaryFolder).find((name) => name === 'typeport' || name === 'typeport.exe')
      : undefined;

    if (!binaryName) {
      absentArtifacts.push(`binary-${platform.name}/typeport`);
    }

    return {
      platform,
      path: binaryName && join(binaryFolder, binaryName),
      asset: `typeport-${platform.target}${binaryName?.endsWith('.exe') ? '.exe' : ''}`
    };
  });
  const npmPackages = listArtifactFiles('npm-packages', '.tgz');
  const nugetPackages = listArtifactFiles('nuget-packages', '.nupkg');
  const pluginFiles = listArtifactFiles('reman-plugin', '');

  if (npmPackages.length === 0) {
    absentArtifacts.push('npm-packages/*.tgz');
  }

  if (nugetPackages.length === 0) {
    absentArtifacts.push('nuget-packages/*.nupkg');
  }

  if (absentArtifacts.length > 0) {
    throw new Error(`the artifacts in ${artifactFolder} lack ${absentArtifacts.join(', ')}`);
  }

  return { binaries, npmPackages, nugetPackages, pluginFiles };
}

async function hasNugetVersion(id, version) {
  const response = await fetch(`https://api.nuget.org/v3-flatcontainer/${id.toLowerCase()}/index.json`);

  if (response.status === 404) {
    return false;
  }

  if (!response.ok) {
    throw new Error(`the NuGet lookup of ${id} failed with HTTP ${response.status}`);
  }

  return (await response.json()).versions.includes(version.toLowerCase());
}

async function pushNugetPackage(packagePath, apiKey) {
  const form = new FormData();

  form.append('package', new Blob([readFileSync(packagePath)]), basename(packagePath));

  const response = await fetch('https://www.nuget.org/api/v2/package', {
    method: 'PUT',
    headers: { 'X-NuGet-ApiKey': apiKey, 'X-NuGet-Client-Version': '6.0.0' },
    body: form
  });

  if (response.status === 409) {
    console.log(`  NuGet has ${basename(packagePath)} already`);
  } else if (!response.ok) {
    throw new Error(`pushing ${basename(packagePath)} to NuGet failed with HTTP ${response.status}`);
  }
}

async function callGitHub(token, url, options = {}) {
  const response = await fetch(url.startsWith('https://') ? url : `https://api.github.com${url}`, {
    ...options,
    headers: {
      Accept: 'application/vnd.github+json',
      Authorization: `Bearer ${token}`,
      'X-GitHub-Api-Version': '2022-11-28',
      ...options.headers
    }
  });

  if (!response.ok && response.status !== 404) {
    throw new Error(`GitHub returned HTTP ${response.status} for ${options.method ?? 'GET'} ${url}`);
  }

  return response.status === 404 ? undefined : response.json();
}

async function releaseOnGitHub(token, tag, version, assets) {
  let release = await callGitHub(token, `/repos/${GITHUB_REPOSITORY}/releases/tags/${tag}`);

  if (!release) {
    release = await callGitHub(token, `/repos/${GITHUB_REPOSITORY}/releases`, {
      method: 'POST',
      body: JSON.stringify({ tag_name: tag, name: `typeport ${version}`, body: `typeport ${version}` })
    });
    console.log(`  created the release ${tag}`);
  }

  const releaseAssetNames = new Set(release.assets.map((asset) => asset.name));

  for (const { name, path } of assets) {
    if (releaseAssetNames.has(name)) {
      console.log(`  the release has ${name} already`);
      continue;
    }

    await callGitHub(token, release.upload_url.replace(/\{.*\}$/, `?name=${encodeURIComponent(name)}`), {
      method: 'POST',
      headers: { 'Content-Type': 'application/octet-stream' },
      body: readFileSync(path)
    });
    console.log(`  uploaded ${name}`);
  }
}

export const PUBLISH_STEPS = ['crates', 'npm', 'nuget', 'github'];

export function parsePublishSteps(only) {
  if (only === undefined) {
    return new Set(PUBLISH_STEPS);
  }

  const steps = only.split(',').map((step) => step.trim());
  const unknownSteps = steps.filter((step) => !PUBLISH_STEPS.includes(step));

  if (unknownSteps.length > 0 || steps.length === 0) {
    throw new Error(`--only takes steps of ${PUBLISH_STEPS.join(', ')}, separated by commas; not \`${only}\``);
  }

  return new Set(steps);
}

async function publishToCrates({ tokens, logAction, isDryRun }) {
  const cratesToPublish = await listAbsentCrates(listCrates(), hasCrateVersion);

  console.log(`\n1. crates.io: ${cratesToPublish.length} crates it lacks`);

  if (cratesToPublish.length > 0) {
    logAction(`run: cargo publish --locked ${cratesToPublish.map((name) => `--package ${name}`).join(' ')}`);

    if (!isDryRun) {
      await publishCrates(cratesToPublish, tokens.CARGO_REGISTRY_TOKEN);
    }
  }
}

// Local npm publication omits provenance because it requires a CI job's OIDC token.
function publishToNpm({ tokens, artifacts, logAction, isDryRun }) {
  const tarballs = orderNpmPackages(dirname(artifacts.npmPackages[0])).filter(
    ({ manifest }) => !hasNpmVersion(manifest.name, manifest.version)
  );

  console.log(`\n2. npm: ${tarballs.length} packages it lacks, platform packages, runtimes, then @typeport/cli`);

  if (tarballs.length === 0) {
    return;
  }

  const npmConfigFolder = mkdtempSync(join(tmpdir(), 'typeport-npm-'));
  const npmConfig = join(npmConfigFolder, '.npmrc');

  try {
    writeFileSync(npmConfig, '//registry.npmjs.org/:_authToken=${NPM_TOKEN}\n', { mode: 0o600 });

    for (const { tarball, manifest } of tarballs) {
      logAction(
        `run: npm publish ${basename(tarball)} --access public --provenance=false  (${manifest.name}@${manifest.version})`
      );

      if (!isDryRun) {
        publishNpmTarball(tarball, manifest, ['--access', 'public', '--provenance=false', '--userconfig', npmConfig], {
          ...process.env,
          NPM_TOKEN: tokens.NPM_TOKEN
        });
      }
    }
  } finally {
    rmSync(npmConfigFolder, { recursive: true, force: true });
  }
}

async function publishToNuget({ tokens, artifacts, version, logAction, isDryRun }) {
  const nugetPackages = [];

  for (const packagePath of orderNugetPackages(artifacts.nugetPackages)) {
    const id = basename(packagePath).slice(0, -`.${version}.nupkg`.length);

    if (!(await hasNugetVersion(id, version))) {
      nugetPackages.push(packagePath);
    }
  }

  console.log(`\n3. NuGet: ${nugetPackages.length} packages it lacks, each after the packages it depends on`);

  for (const packagePath of nugetPackages) {
    logAction(`push: ${basename(packagePath)} to https://www.nuget.org/api/v2/package`);

    if (!isDryRun) {
      await pushNugetPackage(packagePath, tokens.NUGET_API_KEY);
    }
  }
}

async function publishToGitHub({ tokens, artifacts, version, tag, logAction, isDryRun }) {
  const assets = [
    ...artifacts.binaries.map(({ path, asset }) => ({ name: asset, path })),
    ...artifacts.pluginFiles.map((path) => ({ name: basename(path), path }))
  ];

  console.log(`\n4. GitHub: the release ${tag} of ${GITHUB_REPOSITORY}, created when absent, with the assets it lacks`);

  for (const { name } of assets) {
    logAction(`upload: ${name}`);
  }

  if (!isDryRun) {
    await releaseOnGitHub(tokens.GITHUB_TOKEN, tag, version, assets);
  }
}

async function publish({ artifactFolder, envFile, steps, isDryRun }) {
  const tokens = readTokens(envFile, steps);
  const hasArtifactSteps = PUBLISH_STEPS.some((step) => step !== 'crates' && steps.has(step));

  if (hasArtifactSteps && !artifactFolder) {
    throw new Error('--artifacts <folder> is required: the artifacts of a release workflow run');
  }

  const artifacts = hasArtifactSteps ? readArtifacts(artifactFolder) : undefined;
  const version = listCrates().find((crate) => crate.name === 'typeport-cli').version;
  const tag = `v${version}`;
  const logAction = (message) => console.log(isDryRun ? `would ${message}` : message);
  const tagCommit = spawnSync('git', ['rev-parse', '--verify', '--quiet', `${tag}^{commit}`], {
    cwd: repository,
    encoding: 'utf8',
    shell
  }).stdout.trim();
  const head = readCommandOutput('git', ['rev-parse', 'HEAD']).trim();

  if (tagCommit !== head) {
    const tagIssue = tagCommit ? `${tag} names ${tagCommit.slice(0, 10)}, not HEAD` : `there is no tag ${tag}`;

    if (!isDryRun) {
      throw new Error(`${tagIssue}: publish from the commit of the release tag`);
    }

    console.log(`note: ${tagIssue}; a real run refuses to publish`);
  }

  console.log(`typeport ${version}: ${[...steps].join(', ')}${isDryRun ? ' (dry run: nothing is uploaded)' : ''}`);

  const publishContext = { tokens, artifacts, version, tag, logAction, isDryRun };

  if (steps.has('crates')) {
    await publishToCrates(publishContext);
  }

  if (steps.has('npm')) {
    publishToNpm(publishContext);
  }

  if (steps.has('nuget')) {
    await publishToNuget(publishContext);
  }

  if (steps.has('github')) {
    await publishToGitHub(publishContext);
  }
}

async function runRelease() {
  const { positionals, values: options } = parseArgs({
    allowPositionals: true,
    options: {
      out: { type: 'string' },
      artifacts: { type: 'string' },
      'env-file': { type: 'string' },
      only: { type: 'string' },
      'dry-run': { type: 'boolean', default: false }
    }
  });

  switch (positionals[0]) {
    case 'pack':
      packPackages(resolve(options.out ?? join(repository, 'target/release-packages')));
      break;
    case 'crates-to-publish':
      await listCratesToPublish();
      break;
    case 'npm-order':
      listNpmPublishOrder(resolve(positionals[1]));
      break;
    case 'npm-publish':
      publishNpmTarball(resolve(positionals[1]), readTarballManifest(resolve(positionals[1])), positionals.slice(2));
      break;
    case 'nuget-order':
      listNugetPublishOrder(resolve(positionals[1]));
      break;
    case 'publish':
      await publish({
        artifactFolder: options.artifacts && resolve(options.artifacts),
        envFile: resolve(options['env-file'] ?? join(repository, '.env')),
        steps: parsePublishSteps(options.only),
        isDryRun: options['dry-run']
      });
      break;
    default:
      console.error(
        'usage: node scripts/release.mjs pack --out <folder> | crates-to-publish | npm-order <folder> | npm-publish <tarball> [-- <npm publish options>] | nuget-order <folder> | publish [--artifacts <folder>] [--only crates,npm,nuget,github] [--env-file <file>] [--dry-run]'
      );
      process.exit(2);
  }
}

// The tests import this module for its pure functions.
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await runRelease();
}
