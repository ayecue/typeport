import { execFileSync } from 'node:child_process';
import {
  copyFileSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const { values } = parseArgs({
  options: { packages: { type: 'string' }, retain: { type: 'boolean', default: false } }
});
const shell = process.platform === 'win32';
const folder = mkdtempSync(join(tmpdir(), 'typeport-packages-'));
// Isolate package caches from installations outside this test.
const env = {
  ...process.env,
  NUGET_PACKAGES: join(folder, 'nuget-cache'),
  npm_config_cache: join(folder, 'npm-cache')
};
const run = (command, args, cwd) => execFileSync(command, args, { cwd, env, stdio: 'inherit', shell });
const version = readFileSync(join(repository, 'Cargo.toml'), 'utf8').match(/^version = "([^"]+)"/m)[1];
const platforms = JSON.parse(readFileSync(join(repository, 'apps/cli/npm/platforms.json'), 'utf8'));
const exe = process.platform === 'win32' ? 'typeport.exe' : 'typeport';

function getHostPlatform() {
  const report = process.platform === 'linux' ? process.report.getReport() : undefined;
  const libc = report ? (report.header.glibcVersionRuntime ? '-gnu' : '-musl') : '';

  return platforms.find((platform) => platform.name === `${process.platform}-${process.arch}${libc}`);
}

function copyFixtures(project, fixtures) {
  for (const [source, destination] of fixtures) {
    cpSync(join(repository, source), join(project, destination), { recursive: true });
  }
}

const FIXTURES = [
  ['libs/typedef/fixtures/gauge', 'schemas/gauge'],
  ['libs/typedef/fixtures/ruler', 'schemas/ruler'],
  ['libs/duplex/fixtures/calculator', 'protocols/calculator']
];

console.log(`testing in ${folder}`);

const packages = values.packages ? resolve(values.packages) : join(folder, 'packages');

if (!values.packages) {
  run('node', [join(repository, 'scripts/release.mjs'), 'pack', '--out', packages], repository);
}

const host = getHostPlatform();
const binary = join(repository, 'target/dist', exe);
const tools = join(folder, 'tools', host.rid);

run('cargo', ['build', '--quiet', '--profile', 'dist', '-p', 'typeport-cli'], repository);
run(
  'node',
  [
    join(repository, 'apps/cli/npm/scripts/pack.mjs'),
    '--out',
    join(folder, 'cli-npm'),
    '--binary',
    `${host.name}=${binary}`,
    '--only-binaries'
  ],
  repository
);
mkdirSync(tools, { recursive: true });
copyFileSync(binary, join(tools, exe));
run(
  'dotnet',
  [
    'pack',
    join(repository, 'apps/cli/nuget/Typeport.Tools.csproj'),
    `-p:TypeportBinaries=${join(folder, 'tools')}`,
    '-o',
    join(packages, 'nuget')
  ],
  repository
);

const typescript = join(folder, 'typescript');
const tarballs = [join(packages, 'npm'), join(folder, 'cli-npm')].flatMap((tarballFolder) =>
  readdirSync(tarballFolder)
    .filter((name) => name.endsWith('.tgz'))
    .map((name) => join(tarballFolder, name))
);

mkdirSync(join(typescript, 'src'), { recursive: true });
copyFixtures(typescript, FIXTURES);
writeFileSync(join(typescript, 'package.json'), '{ "name": "sample", "private": true, "type": "module" }\n');
writeFileSync(
  join(typescript, 'typeport.toml'),
  `[[target]]
language = "ts"
folders = ["schemas/gauge", "schemas/ruler", "protocols/calculator"]
output = "src/generated"
codecs = ["binary", "json"]
role = "client"
`
);
writeFileSync(
  join(typescript, 'tsconfig.json'),
  `${JSON.stringify({
    compilerOptions: {
      target: 'ES2022',
      module: 'NodeNext',
      moduleResolution: 'NodeNext',
      strict: true,
      verbatimModuleSyntax: true,
      skipLibCheck: false,
      types: [],
      rootDir: 'src',
      outDir: 'dist'
    },
    include: ['src']
  })}\n`
);
writeFileSync(
  join(typescript, 'src/main.ts'),
  `import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { JsonReader, JsonWriter } from '@typeport/typecast-json';

import * as calculator from './generated/calculator.client.js';
import { Gauge } from './generated/gauge.js';
import { Ruler, Unit } from './generated/ruler.js';

const gauge = new Gauge({ ruler: new Ruler({ length: 3, marks: 7 }), unit: Unit.Inch });
const binary = new BinaryWriter();
const json = new JsonWriter();

gauge.write(binary);
gauge.writeJson(json);

const fromBinary = Gauge.read(new BinaryReader(binary.getBytes()));
const fromJson = Gauge.readJson(JsonReader.parse(json.getText()));

if (fromBinary.ruler.marks !== 7 || fromJson.unit !== Unit.Inch || Object.keys(calculator).length === 0) {
  throw new Error('the round trip changed the gauge');
}

console.log(\`TypeScript round trip: \${json.getText()}\`);
`
);
run('npm', ['install', '--no-audit', '--no-fund', ...tarballs], typescript);
run('npx', ['typeport', 'generate'], typescript);
run(join(repository, 'node_modules/.bin', shell ? 'tsc.cmd' : 'tsc'), ['-p', 'tsconfig.json'], typescript);
run('node', ['dist/main.js'], typescript);

const csharp = join(folder, 'csharp');

mkdirSync(csharp, { recursive: true });
copyFixtures(csharp, FIXTURES);
writeFileSync(
  join(csharp, 'nuget.config'),
  `<?xml version="1.0" encoding="utf-8"?>
<configuration>
  <packageSources>
    <clear />
    <add key="packages" value="${join(packages, 'nuget')}" />
  </packageSources>
</configuration>
`
);
writeFileSync(
  join(csharp, 'Sample.csproj'),
  `<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net10.0</TargetFramework>
    <Nullable>enable</Nullable>
    <TreatWarningsAsErrors>true</TreatWarningsAsErrors>
    <RootNamespace>Sample</RootNamespace>
  </PropertyGroup>

  <ItemGroup>
    <PackageReference Include="Typeport.Tools" Version="${version}" PrivateAssets="all" />
    <PackageReference Include="Typeport.Typecast.Json" Version="${version}" />
    <PackageReference Include="Typeport.Duplex.Core" Version="${version}" />
  </ItemGroup>

  <ItemGroup>
    <TypeportSchema Include="schemas/gauge" Codecs="binary;json" />
    <TypeportSchema Include="schemas/ruler" Codecs="binary;json" />
    <TypeportProtocol Include="protocols/calculator" Role="provider" Namespace="Sample.Calculator" />
  </ItemGroup>
</Project>
`
);
writeFileSync(
  join(csharp, 'Program.cs'),
  `using Sample.Generated;
using Typeport.Typecast.Binary.Read;
using Typeport.Typecast.Binary.Write;
using Typeport.Typecast.Json.Read;
using Typeport.Typecast.Json.Write;

var gauge = new Gauge(ruler: new Ruler(length: 3, marks: 7), unit: Unit.Inch);
var binary = new BinaryWriter();
var json = new JsonWriter();

GaugeCodec.Write(binary, gauge);
GaugeCodec.Write(json, gauge);

var fromBinary = GaugeCodec.Read(new BinaryReader(binary.ToArray()));
var fromJson = GaugeCodec.Read(JsonReader.Parse(json.GetText()));

if (fromBinary.Ruler.Marks != 7 || fromJson.Unit != Unit.Inch)
{
    throw new System.Exception("the round trip changed the gauge");
}

System.Console.WriteLine($"C# round trip: {json.GetText()}");
`
);
run('dotnet', ['run', '--nologo'], csharp);

const rust = join(folder, 'rust');
const crates = readdirSync(join(packages, 'crates')).filter((name) => name.endsWith('.crate'));

mkdirSync(join(rust, 'crates'), { recursive: true });
for (const crate of crates) {
  run('tar', ['-xzf', join(packages, 'crates', crate), '-C', join(rust, 'crates')], rust);
}

const app = join(rust, 'app');
const crateFolders = crates.map((crate) => crate.replace(/\.crate$/, ''));

mkdirSync(join(app, 'src/generated'), { recursive: true });
copyFixtures(app, FIXTURES);
writeFileSync(
  join(rust, 'Cargo.toml'),
  `[workspace]
resolver = "3"
members = ["app", "crates/*"]

[patch.crates-io]
${crateFolders.map((name) => `${name.replace(`-${version}`, '')} = { path = "crates/${name}" }`).join('\n')}
`
);
writeFileSync(
  join(app, 'Cargo.toml'),
  `[package]
name = "app"
edition = "2024"
publish = false

[dependencies]
duplex-core = "${version}"
typecast-binary = "${version}"
typecast-core = "${version}"
typecast-json = "${version}"
typedef-core = "${version}"
`
);
writeFileSync(
  join(app, 'src/main.rs'),
  `mod generated {
    pub mod calculator_provider;
    pub mod gauge;
    pub mod ruler;
}

use typecast_binary::Binary;
use typecast_core::Codec;
use typecast_json::Json;

fn main() {
    let gauge = generated::gauge::Gauge {
        ruler: generated::ruler::Ruler { length: 3, marks: 7 },
        unit: generated::ruler::Unit::Inch,
        ..generated::gauge::Gauge::default()
    };
    let binary = Binary::to_bytes(&gauge).expect("encodes");
    let json = Json::to_bytes(&gauge).expect("encodes");

    assert_eq!(Binary::from_bytes::<generated::gauge::Gauge>(&binary).expect("decodes"), gauge);
    assert_eq!(Json::from_bytes::<generated::gauge::Gauge>(&json).expect("decodes"), gauge);
    println!("Rust round trip: {}", String::from_utf8(json).expect("JSON text"));
}
`
);
writeFileSync(
  join(app, 'typeport.toml'),
  `[[target]]
language = "rs"
folders = ["schemas/gauge", "schemas/ruler"]
output = "src/generated"
codecs = ["binary", "json"]

[[target]]
language = "rs"
folders = ["protocols/calculator"]
output = "src/generated"
role = "provider"
`
);
// Isolate the sample's build output from this repository.
env.CARGO_TARGET_DIR = join(folder, 'target');
run('cargo', ['run', '--quiet', '-p', 'typeport-cli', '--', 'generate', '--config', join(app, 'typeport.toml')], rust);
run(
  'cargo',
  ['run', '--quiet', '-p', 'typeport-cli', '--', 'generate', '--check', '--config', join(app, 'typeport.toml')],
  rust
);
run('cargo', ['run', '--quiet', '-p', 'app'], rust);

if (!values.retain) {
  rmSync(folder, { recursive: true, force: true });
}

console.log('the packages work on their own');
