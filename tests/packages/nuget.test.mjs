import assert from 'node:assert/strict';
import { cpSync, existsSync, readdirSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { before, test } from 'node:test';

import { listLibrariesWithoutSources } from '../../scripts/source-packages.mjs';
import { copyProtocol, copySchemas, createWorkspace, repository, run, version } from './support.mjs';

const { folder, feed } = createWorkspace('nuget');
const sample = join(folder, 'Sample');
const plugin = join(folder, 'Plugin');
const generated = join(sample, 'obj/Debug/net10.0/typeport');
const packages = readdirSync(feed).filter((file) => file.endsWith('.nupkg'));
const ids = packages.map((file) => file.slice(0, -`.${version}.nupkg`.length));

before(() => {
  Object.assign(process.env, {
    DOTNET_CLI_UI_LANGUAGE: 'en',
    NUGET_PACKAGES: join(folder, 'cache'),
    TYPEPORT_FEED: feed,
    TypeportVersion: version
  });
  copySchemas(sample);
  for (const name of ['migration', 'conversion']) {
    cpSync(join(repository, 'tests/typedef/fixtures', name), join(sample, 'schemas', name), { recursive: true });
  }
  copySchemas(plugin);
  copyProtocol(plugin, 'calculator');
  copyProtocol(plugin, 'tracking');
  cpSync(join(repository, 'tests/typecast/fixtures/minors'), join(plugin, 'schemas/minors'), {
    recursive: true
  });
  run(sample, 'dotnet', 'build');
});

test('should pack a README and a source variant for each library', () => {
  assert(ids.includes('Typeport.Duplex.Core'));
  assert(ids.includes('Typeport.Duplex.OpenTelemetry'));
  assert.deepEqual(listLibrariesWithoutSources(ids), []);
  for (const file of packages) {
    assert(file.endsWith(`.${version}.nupkg`), file);
    assert.match(run(feed, 'unzip', '-p', file, '*.nuspec'), /<readme>README.md<\/readme>/, file);
    assert.match(run(feed, 'unzip', '-Z1', file), /^README\.md$/m, file);
  }
});

test('should run the generated binary and JSON codecs', () => {
  run(sample, 'dotnet', 'run', '--no-build');
});

test('should generate older types only for the schema that requests them', () => {
  assert(existsSync(join(generated, 'migration.g.cs')));
  assert(!existsSync(join(generated, 'migration.v1.g.cs')));
  assert(existsSync(join(generated, 'conversion.v1.g.cs')));
  assert(!existsSync(join(generated, 'conversion.v1.migration.g.cs')));
});

test('should identify an unsupported tool runtime before generation', () => {
  assert.throws(() => run(sample, 'dotnet', 'build', '--no-restore', '-p:TypeportRid=missing-target'), {
    stdout: /Typeport\.Tools has no typeport binary for missing-target/
  });
});

test('should skip unchanged schemas and regenerate after a history change', () => {
  const build = () => run(sample, 'dotnet', 'build', '--no-restore', '-v:n');
  assert.match(build(), /Skipping target "_TypeportGenerateFolders" because all output files are up-to-date/);
  const later = new Date(Date.now() + 60000);
  utimesSync(join(sample, 'schemas/ruler/.history/1.data'), later, later);
  assert.match(build(), /Typeport: schemas\/ruler/);
});

test('should reject a newer generated code contract', () => {
  const project = join(folder, 'Mismatch');
  const ruler = readFileSync(join(generated, 'ruler.g.cs'), 'utf8');
  writeFileSync(join(project, 'Ruler.g.cs'), ruler.replaceAll('GeneratedCode_0_1', 'GeneratedCode_0_2'));
  assert.throws(() => run(project, 'dotnet', 'build'), { stdout: /error CS\d+: .*GeneratedCode_0_2/ });
});

test('should respect an in-project output folder', () => {
  run(sample, 'dotnet', 'build', '-p:TypeportOutput=Generated/');
  assert(existsSync(join(sample, 'Generated/gauge.g.cs')));
});

for (const [role, peer] of [
  ['Client', 'Provider'],
  ['Provider', 'Client']
]) {
  test(`should compile the ${role.toLowerCase()} without the other role`, () => {
    const project = join(folder, role);
    cpSync(join(folder, 'Role'), project, { recursive: true });
    copyProtocol(project, 'calculator');
    run(project, 'dotnet', 'build', `-p:Role=${role}`);
    const { targets, libraries } = JSON.parse(readFileSync(join(project, 'obj/project.assets.json')));
    const desktop = targets['net10.0'];
    const portable = targets['netstandard2.1'] ?? targets['.NETStandard,Version=v2.1'];
    assert(`Typeport.Duplex.${role}/${version}` in desktop);
    assert(`Typeport.Duplex.${role}.Sources/${version}` in portable);
    assert(`Typeport.Duplex.OpenTelemetry/${version}` in desktop);
    assert(`Typeport.Duplex.OpenTelemetry.Sources/${version}` in portable);
    assert(!Object.keys(libraries).some((name) => name.startsWith(`Typeport.Duplex.${peer}`)));
    const usesAspNet = (target) =>
      Object.values(target).some((pkg) => pkg.frameworkReferences?.includes('Microsoft.AspNetCore.App'));
    assert.equal(usesAspNet(desktop), role === 'Provider');
    assert.equal(usesAspNet(portable), false);
  });
}

test('should expose the same public and protected declarations from sources and assemblies', () => {
  const runner = join(folder, 'api-parity');
  run(runner, 'dotnet', 'build');
  const libraries = ids.filter((id) => id !== 'Typeport.Tools' && !id.endsWith('.Sources'));
  const [binary, sources] = ['', '.Sources'].map((suffix) => {
    const project = join(folder, `Libraries${suffix}`);
    if (suffix) cpSync(join(import.meta.dirname, 'nuget/Libraries'), project, { recursive: true });
    process.env.TypeportLibraries = libraries.map((name) => name + suffix).join(';');
    run(project, 'dotnet', 'build');
    return join(project, 'bin/Debug');
  });

  function readDeclarations(output, assemblies) {
    const files = assemblies.map((file) => join(output, file));
    const declarations = JSON.parse(run(runner, 'dotnet', 'bin/Debug/net10.0/ApiParity.dll', ...files));
    assert(declarations.length > 0);
    assert.equal(new Set(declarations).size, declarations.length);
    return declarations.sort();
  }

  const assemblies = libraries.map((id) => `${id}.dll`);
  for (const target of ['netstandard2.1', 'net10.0']) {
    const output = join(sources, target);
    assert(!readdirSync(output).some((file) => file.startsWith('Typeport.')));
    assert.deepEqual(readDeclarations(output, ['Libraries.dll']), readDeclarations(join(binary, target), assemblies));
  }
});

test('should run a .NET Standard plugin without Typeport assemblies', () => {
  const app = join(folder, 'App');
  run(app, 'dotnet', 'run', '-c', 'Release');
  run(plugin, 'dotnet', 'build', '-c', 'Release', '--no-restore', '-p:ImplicitUsings=enable');
  for (const output of [join(plugin, 'bin/Release/netstandard2.1'), join(app, 'bin/Release/net10.0')]) {
    assert.deepEqual(
      readdirSync(output).filter((file) => file.startsWith('Typeport.')),
      []
    );
  }
});
