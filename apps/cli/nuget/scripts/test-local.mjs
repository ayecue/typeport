import { execFileSync, spawnSync } from 'node:child_process';
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  utimesSync,
  writeFileSync
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const nugetFolder = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repository = resolve(nugetFolder, '../../..');
const platforms = JSON.parse(readFileSync(join(repository, 'apps/cli/npm/platforms.json'), 'utf8'));
const { values } = parseArgs({
  options: { binary: { type: 'string' }, retain: { type: 'boolean', default: false } }
});
const folder = mkdtempSync(join(tmpdir(), 'typeport-nuget-'));
// NuGet caches packages by version, so repacking the same version requires an isolated cache.
const env = { ...process.env, NUGET_PACKAGES: join(folder, 'packages') };
const run = (command, args, cwd) => execFileSync(command, args, { cwd, env, stdio: 'inherit' });
const capture = (command, args, cwd) => spawnSync(command, args, { cwd, env, encoding: 'utf8' });

function getHostRid() {
  const report = process.platform === 'linux' ? process.report.getReport() : undefined;
  const libc = report ? (report.header.glibcVersionRuntime ? '-gnu' : '-musl') : '';
  const name = `${process.platform}-${process.arch}${libc}`;

  return platforms.find((platform) => platform.name === name).rid;
}

const exe = process.platform === 'win32' ? 'typeport.exe' : 'typeport';
const binary = values.binary ?? join(repository, 'target', 'dist', exe);

if (!values.binary) {
  run('cargo', ['build', '--quiet', '--profile', 'dist', '-p', 'typeport-cli'], repository);
}

const feed = join(folder, 'feed');
const binaries = join(folder, 'binaries');
const project = join(folder, 'Sample');
const version = readFileSync(join(repository, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1];

console.log(`testing in ${folder}`);
mkdirSync(join(binaries, getHostRid()), { recursive: true });
copyFileSync(binary, join(binaries, getHostRid(), exe));
run(
  'dotnet',
  [
    'pack',
    join(nugetFolder, 'Typeport.Tools.csproj'),
    `-p:TypeportBinaries=${binaries}`,
    `-p:Version=${version}`,
    '-o',
    feed
  ],
  repository
);

for (const runtime of [
  'libs/typedef/dotnet/typedef-core/src/Typeport.Typedef.Core.csproj',
  ...[
    'typecast-core/src/Typeport.Typecast.Core.csproj',
    'typecast-binary/src/Typeport.Typecast.Binary.csproj',
    'typecast-json/src/Typeport.Typecast.Json.csproj'
  ].map((path) => `libs/typecast/dotnet/${path}`)
]) {
  run('dotnet', ['pack', join(repository, runtime), `-p:Version=${version}`, '-o', feed], repository);
}

for (const name of ['gauge', 'ruler']) {
  cpSync(join(repository, 'libs/typedef/fixtures', name), join(project, 'schemas', name), { recursive: true });
}

writeFileSync(
  join(folder, 'nuget.config'),
  `<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <packageSources>
    <clear />
    <add key="local" value="${feed}" />
  </packageSources>
</configuration>
`
);
writeFileSync(
  join(project, 'Sample.csproj'),
  `<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net10.0</TargetFramework>
    <Nullable>enable</Nullable>
    <TreatWarningsAsErrors>true</TreatWarningsAsErrors>
    <RootNamespace>Sample</RootNamespace>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Typeport.Tools" Version="${version}" />
    <PackageReference Include="Typeport.Typecast.Binary" Version="${version}" />
    <PackageReference Include="Typeport.Typecast.Json" Version="${version}" />
  </ItemGroup>

  <ItemGroup>
    <TypeportSchema Include="schemas/gauge" Codecs="binary;json" />
    <TypeportSchema Include="schemas/ruler" Codecs="binary;json" />
  </ItemGroup>
</Project>
`
);
writeFileSync(
  join(project, 'Program.cs'),
  `using Sample.Generated;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;

var gauge = new Gauge(ruler: new Ruler(length: 3, marks: 7), unit: Unit.Inch, reading: new Reading.Measured(new Ruler(marks: 9)));
var binary = new BinaryWriter();

GaugeCodec.Write(binary, gauge);

var fromBinary = GaugeCodec.Read(new BinaryReader(binary.ToArray()));
var json = new JsonWriter();

GaugeCodec.Write(json, gauge);

var text = json.GetText();
var fromJson = GaugeCodec.Read(JsonReader.Parse(text));

if (fromBinary.Ruler.Marks != 7 || fromJson.Unit != Unit.Inch || fromJson.Label != "gauge")
{
    throw new System.Exception("the round trip changed the gauge");
}

System.Console.WriteLine($"round trip: {text}");
`
);

const build = () => capture('dotnet', ['build', '-v:n', '--nologo'], project);
const first = build();

if (first.status !== 0) {
  throw new Error(`the first build fails:\n${first.stdout}${first.stderr}`);
}

const generatedFile = join(project, 'obj/Debug/net10.0/typeport/gauge.g.cs');

console.log(`generated ${readFileSync(generatedFile, 'utf8').split('\n')[0]}`);
run('dotnet', ['run', '--no-build'], project);

const second = build();

if (!second.stdout.includes('Skipping target "_TypeportGenerateFolders" because all output files are up-to-date')) {
  throw new Error(`the second build generates again:\n${second.stdout}`);
}

console.log('a build without changes skips generation');

const history = join(project, 'schemas/ruler/.history/1.data');
const later = new Date(Date.now() + 60_000);

utimesSync(history, later, later);

const third = build();

if (!third.stdout.includes('Typeport: schemas/ruler')) {
  throw new Error(`the build after a history change doesn't generate:\n${third.stdout}`);
}

console.log('a newer history file regenerates');

const mismatch = join(folder, 'Mismatch');

mkdirSync(mismatch, { recursive: true });
writeFileSync(
  join(mismatch, 'Mismatch.csproj'),
  readFileSync(join(project, 'Sample.csproj'), 'utf8').replace(/<TypeportSchema[^>]*\/>\n/g, '')
);
writeFileSync(
  join(mismatch, 'Ruler.g.cs'),
  readFileSync(join(project, 'obj/Debug/net10.0/typeport/ruler.g.cs'), 'utf8').replaceAll(
    'GeneratedCode_0_1',
    'GeneratedCode_0_2'
  )
);
writeFileSync(join(mismatch, 'Program.cs'), 'System.Console.WriteLine();\n');

const failure = capture('dotnet', ['build', '--nologo'], mismatch);

if (failure.status === 0 || !failure.stdout.includes('GeneratedCode_0_2')) {
  throw new Error(`the build against the older runtime doesn't name the marker:\n${failure.stdout}`);
}

console.log(
  `as expected, generated code needing contract 0.2 fails:\n${failure.stdout.split('\n').find((line) => line.includes('GeneratedCode_0_2'))}`
);

const inProject = capture('dotnet', ['build', '--nologo', '-p:TypeportOutput=Generated/'], project);

if (inProject.status !== 0 || !existsSync(join(project, 'Generated/gauge.g.cs'))) {
  throw new Error(`TypeportOutput doesn't write into the project:\n${inProject.stdout}`);
}

console.log('TypeportOutput writes into the project');

if (!values.retain) {
  rmSync(folder, { recursive: true, force: true });
}

console.log('the NuGet packages work');
