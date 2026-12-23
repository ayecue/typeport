import { execFileSync, spawnSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const repository = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const { values } = parseArgs({ options: { retain: { type: 'boolean', default: false } } });
const folder = mkdtempSync(join(tmpdir(), 'typeport-rust-'));
const run = (command, args, cwd) => execFileSync(command, args, { cwd, stdio: 'inherit' });
const crate = (name, path) => `${name} = { path = ${JSON.stringify(join(repository, path))} }`;
const dependencies = [
  crate('typedef-core', 'libs/typedef/rs/typedef-core'),
  crate('typecast-core', 'libs/typecast/rs/typecast-core'),
  crate('typecast-binary', 'libs/typecast/rs/typecast-binary'),
  crate('typecast-json', 'libs/typecast/rs/typecast-json')
];
const main = `mod generated;

use generated::{gauge, ruler};
use typecast_binary::{Binary, BinaryReader};
use typecast_core::{BorrowDecode, Codec};
use typecast_json::Json;

fn main() {
    let submit = generated::text_provider::Submit { body: "東".into() };
    let bytes = Binary::to_bytes(&submit).expect("encodes UTF-16LE");
    assert_eq!(bytes, [2, 0x71, 0x67]);
    let view = generated::text_provider::SubmitRef::decode_ref(&mut BinaryReader::new(&bytes)).expect("request view");
    let owned = view.into_owned();
    drop(bytes);
    assert_eq!(owned.body, "東");
    let label = generated::camera::Label { text: "東".into() };
    assert_eq!(Json::to_bytes(&label).unwrap(), r#"{"text":"東"}"#.as_bytes());
    let data = generated::camera::Data {
        reader: 3,
        field_reader: 7,
        foo: 1,
        bar: 2,
        baz: 4,
    };
    let encoded = Binary::to_bytes(&data).expect("encodes");
    assert_eq!(Binary::from_bytes::<generated::camera::Data>(&encoded).expect("decodes"), data);
    let gauge = gauge::Gauge {
        ruler: ruler::Ruler { length: 3, marks: 7 },
        unit: ruler::Unit::Inch,
        ..gauge::Gauge::default()
    };
    let binary = Binary::to_bytes(&gauge).expect("encodes");
    let json = Json::to_bytes(&gauge).expect("encodes");

    assert_eq!(Binary::from_bytes::<gauge::Gauge>(&binary).expect("decodes"), gauge);
    assert_eq!(Json::from_bytes::<gauge::Gauge>(&json).expect("decodes"), gauge);
    println!("round trip: {}", String::from_utf8(json).expect("JSON text"));
}
`;

console.log(`testing in ${folder}`);
run('cargo', ['build', '--quiet', '--profile', 'dist', '-p', 'typeport-cli'], repository);
writeFileSync(join(folder, 'Cargo.toml'), '[workspace]\nresolver = "3"\nmembers = ["generated", "summary"]\n');

const generated = join(folder, 'generated');

mkdirSync(join(generated, 'src'), { recursive: true });
for (const schema of ['gauge', 'ruler']) {
  cpSync(join(repository, 'libs/typedef/fixtures', schema), join(generated, 'schemas', schema), { recursive: true });
}
cpSync(join(repository, 'libs/duplex/fixtures/calculator'), join(generated, 'protocols/calculator'), {
  recursive: true
});
mkdirSync(join(generated, 'protocols/text'), { recursive: true });
writeFileSync(
  join(generated, 'protocols/text/model.protocol'),
  `use core 1.0;
protocol Text = "text" {
    provider Server { message Submit { body: string<utf16le> } -> string<utf16le> }
    client Browser {}
}
`
);
// Bounds near a constant, such as π/2, long numbers and variants sharing a word, which Clippy flags in generated code.
mkdirSync(join(generated, 'schemas/camera'), { recursive: true });
writeFileSync(
  join(generated, 'schemas/camera/model.schema'),
  `struct View {
    pitch: f32(-1.5708..=1.5708),
    yaw: f64(-3.14159..=3.14159),
    zoom: f64(0.5..=100000.25),
    range: u64(0..=10000000) = 1000000,
    dessert: Dessert = BlackForestCake,
}

enum Dessert {
    BlackForestCake,
    HummingbirdCake,
    BattenbergCake,
}

enum Status { Ok, Err, Unknown }
struct Data { foo: u32, bar: u32, baz: u32, reader: u32, field_reader: u32 }
struct Label { text: string<utf16le> }
`
);
writeFileSync(
  join(generated, 'Cargo.toml'),
  `[package]\nname = "generated"\nedition = "2024"\n\n[dependencies]\n${[
    ...dependencies,
    crate('duplex-core', 'libs/duplex/rs/duplex-core')
  ].join('\n')}\n`
);
writeFileSync(
  join(generated, 'typeport.toml'),
  `[[target]]
language = "rs"
folders = ["schemas/camera", "schemas/gauge", "schemas/ruler"]
output = "src/generated"
codecs = ["binary", "json"]

[[target]]
language = "rs"
folders = ["protocols/calculator", "protocols/text"]
output = "src/generated"
role = "provider"
migrations = true
`
);
writeFileSync(
  join(generated, 'src/generated.rs'),
  'pub mod calculator_provider;\npub mod camera;\npub mod calculator_v1_provider;\npub mod calculator_v1_provider_migration;\npub mod gauge;\npub mod ruler;\npub mod text_provider;\n'
);
writeFileSync(join(generated, 'src/main.rs'), main);
run(join(repository, 'target/dist/typeport'), ['commit', '--confirmed', 'schemas/camera', 'protocols/text'], generated);
run(join(repository, 'target/dist/typeport'), ['generate'], generated);
run(join(repository, 'target/dist/typeport'), ['generate', '--check'], generated);

const summary = join(folder, 'summary');

cpSync(join(repository, 'examples/custom-language/src'), join(summary, 'src'), { recursive: true });
writeFileSync(
  join(summary, 'Cargo.toml'),
  `[package]\nname = "typeport-example-custom-language"\nedition = "2024"\n\n[[bin]]\nname = "typeport-summary"\npath = "src/main.rs"\n\n[dependencies]\nserde = { version = "1", features = ["derive"] }\n${[
    `typeport-cli = { path = ${JSON.stringify(join(repository, 'apps/cli'))}, default-features = false }`,
    crate('typeport-generator-core', 'libs/generator/core')
  ].join('\n')}\n`
);
run('cargo', ['run', '--quiet', '-p', 'generated'], folder);
run('cargo', ['clippy', '--quiet', '-p', 'generated', '--', '-D', 'warnings', '-W', 'clippy::pedantic'], folder);
console.log('the generated code passes clippy::pedantic');

run(
  'cargo',
  [
    'run',
    '--quiet',
    '-p',
    'typeport-example-custom-language',
    '--',
    'generate',
    'summary',
    join(generated, 'schemas/gauge'),
    '--out',
    join(summary, 'out')
  ],
  folder
);

const summaryText = readFileSync(join(summary, 'out/gauge.txt'), 'utf8');

if (!summaryText.startsWith('Summary of gauge 1.1\nimport ruler\ntype Gauge')) {
  throw new Error(`the summary command writes another summary:\n${summaryText}`);
}

console.log(`the summary language generates:\n${summaryText.trim()}`);

const gaugeFile = join(generated, 'src/generated/gauge.rs');

writeFileSync(gaugeFile, readFileSync(gaugeFile, 'utf8').replaceAll('GENERATED_CODE_0_1', 'GENERATED_CODE_0_2'));

const failure = spawnSync('cargo', ['build', '--quiet', '-p', 'generated'], { cwd: folder, encoding: 'utf8' });

if (failure.status === 0 || !failure.stderr.includes('GENERATED_CODE_0_2')) {
  throw new Error(`the build against the older runtime doesn't name the marker:\n${failure.stderr}`);
}

console.log(
  `as expected, generated code needing contract 0.2 fails:\n${failure.stderr
    .split('\n')
    .filter((line) => line.includes('GENERATED_CODE_0_2'))
    .slice(0, 2)
    .join('\n')}`
);

if (!values.retain) {
  rmSync(folder, { recursive: true, force: true });
}

console.log('the Rust paths work');
