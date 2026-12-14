import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const npmFolder = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repository = resolve(npmFolder, '../../..');
const { values } = parseArgs({
  options: { binary: { type: 'string' }, retain: { type: 'boolean', default: false } }
});
const shell = process.platform === 'win32';
const run = (command, args, cwd) => execFileSync(command, args, { cwd, stdio: 'inherit', shell });

function getHostPlatform() {
  const report = process.platform === 'linux' ? process.report.getReport() : undefined;
  const libc = report ? (report.header.glibcVersionRuntime ? '-gnu' : '-musl') : '';

  return `${process.platform}-${process.arch}${libc}`;
}

function expectFailure(command, args, cwd, text) {
  const result = spawnSync(command, args, { cwd, encoding: 'utf8', shell });
  const output = `${result.stdout}${result.stderr}`;

  if (result.status === 0 || !output.includes(text)) {
    throw new Error(`\`${command} ${args.join(' ')}\` didn't fail with "${text}":\n${output}`);
  }

  console.log(
    `as expected, \`${command} ${args.join(' ')}\` fails:\n${output.trim().split('\n').slice(0, 3).join('\n')}`
  );
}

const binary =
  values.binary ?? join(repository, 'target', 'dist', process.platform === 'win32' ? 'typeport.exe' : 'typeport');

if (!values.binary) {
  run('cargo', ['build', '--quiet', '--profile', 'dist', '-p', 'typeport-cli'], repository);
}

const folder = mkdtempSync(join(tmpdir(), 'typeport-npm-'));
const packages = join(folder, 'packages');
const project = join(folder, 'project');

console.log(`testing in ${folder}`);
run(
  'node',
  [join(repository, 'scripts/pack.mjs'), '--prebuilt', '--out', packages, '--binary', `${getHostPlatform()}=${binary}`],
  repository
);
run('pnpm', ['pack', '--pack-destination', packages], join(npmFolder, 'cli'));

const runtimes = ['typedef-core', 'typecast-core', 'typecast-binary', 'typecast-json'];

run('pnpm', [...runtimes.flatMap((name) => ['--filter', `@typeport/${name}`]), 'build'], repository);
for (const [part, name] of runtimes.map((name) => [name.split('-')[0], name])) {
  run('pnpm', ['pack', '--pack-destination', packages], join(repository, 'libs', part, 'ts', name));
}

mkdirSync(join(project, 'src'), { recursive: true });
for (const name of ['gauge', 'ruler']) {
  cpSync(join(repository, 'libs/typedef/fixtures', name), join(project, 'schemas', name), { recursive: true });
}

writeFileSync(
  join(project, 'package.json'),
  `${JSON.stringify({ name: 'sample', private: true, type: 'module' }, null, 2)}\n`
);
writeFileSync(
  join(project, 'typeport.toml'),
  `[[target]]
language = "ts"
folders = ["schemas/gauge", "schemas/ruler"]
output = "src/generated"
codecs = ["binary", "json"]
`
);
writeFileSync(
  join(project, 'tsconfig.json'),
  `${JSON.stringify(
    {
      compilerOptions: {
        target: 'ES2022',
        module: 'NodeNext',
        moduleResolution: 'NodeNext',
        strict: true,
        noUnusedLocals: true,
        verbatimModuleSyntax: true,
        types: [],
        rootDir: 'src',
        outDir: 'dist'
      },
      include: ['src']
    },
    null,
    2
  )}\n`
);
writeFileSync(
  join(project, 'src/main.ts'),
  `import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { JsonReader, JsonWriter } from '@typeport/typecast-json';

import { Gauge, Reading } from './generated/gauge.js';
import { Ruler, Unit } from './generated/ruler.js';

const gauge = new Gauge({
  ruler: new Ruler({ length: 3, marks: 7 }),
  unit: Unit.Inch,
  reading: new Reading.Measured({ value: new Ruler({ marks: 9 }) })
});
const binary = new BinaryWriter();

gauge.write(binary);

const fromBinary = Gauge.read(new BinaryReader(binary.getBytes()));
const json = new JsonWriter();

gauge.writeJson(json);

const fromJson = Gauge.readJson(JsonReader.parse(json.getText()));

if (fromBinary.ruler.marks !== 7 || fromJson.unit !== Unit.Inch || fromJson.label !== 'gauge') {
  throw new Error('the round trip changed the gauge');
}

console.log(\`round trip: \${json.getText()}\`);
`
);

const tarballs = readdirSync(packages)
  .filter((name) => name.endsWith('.tgz'))
  .map((name) => join(packages, name));

run('npm', ['install', '--no-audit', '--no-fund', '--offline', ...tarballs], project);
run('npx', ['typeport', 'generate'], project);
run('npx', ['typeport', 'generate', '--check'], project);

const platformFolder = join(project, 'node_modules/@typeport', `cli-${getHostPlatform()}`);

renameSync(platformFolder, `${platformFolder}.moved`);
expectFailure('npx', ['typeport', '--version'], project, `@typeport/cli-${getHostPlatform()} isn't installed`);
renameSync(`${platformFolder}.moved`, platformFolder);

const tsc = join(repository, 'node_modules', '.bin', process.platform === 'win32' ? 'tsc.cmd' : 'tsc');

run(tsc, ['-p', 'tsconfig.json'], project);
run('node', ['dist/main.js'], project);

for (const file of ['index.js', 'index.d.ts']) {
  const path = join(project, 'node_modules/@typeport/typecast-json/dist', file);

  writeFileSync(path, readFileSync(path, 'utf8').replace(/^.*GENERATED_CODE_0_1.*$/gm, ''));
}

expectFailure(tsc, ['-p', 'tsconfig.json'], project, 'GENERATED_CODE_0_1');
expectFailure('node', ['dist/generated/gauge.js'], project, 'GENERATED_CODE_0_1');

if (!values.retain) {
  rmSync(folder, { recursive: true, force: true });
}

console.log('the npm packages work');
