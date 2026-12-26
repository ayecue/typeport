use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary, Version};
use typedef_test_support::{DECLARATION_RENAMES, GeneratedFixture};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_ts::{TsGenerator, TsOptions};

fn create_options() -> TsOptions {
    TsOptions::default()
        .with_package("@typeport/typecast-binary", "../src/index.js")
        .with_suffix(".generated")
}

fn create_fixture(name: &str) -> GeneratedFixture {
    GeneratedFixture::with_path(
        name,
        Path::new(env!("TYPECAST")).join(format!("ts/typecast-binary/test/{name}.generated.ts")),
        "UPDATE_TS",
        "typecast-binary-ts",
    )
}

#[test]
fn should_resolve_runtime_names_inside_generated_union_variants() {
    let schema = Schema::parse(
        r#"
        const TYPECAST_BINARY_0_1: u8 = 5;
        const PATTERN_0: u8 = 6;
        const BODY: u8 = 7;
        union Tag {
            BinaryReader { labels: record<string(match "[a-z]+")> },
        }
        "#,
    )
    .unwrap();
    let module = SchemaModule::from_schema(ModuleName::new("aliases"), &schema, "aliases")
        .with_codecs(CodecSet::new(["binary"]));
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    create_fixture("aliases").assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_binary_codec_of_the_fixture() {
    for (name, renames) in [("declarations", DECLARATION_RENAMES), ("strings", &[])] {
        let fixture = create_fixture(name);
        let schema = fixture.read_schema(renames);
        let module = SchemaModule::from_schema(
            ModuleName::new(name),
            &schema,
            format!("libs/typedef/fixtures/{name}.schema"),
        )
        .with_codecs(CodecSet::new(["binary"]));
        let files = TsGenerator
            .generate_schema(&module, &create_options())
            .unwrap();

        fixture.assert_up_to_date(&files[0].text);
    }
}

#[test]
fn should_generate_the_binary_codec_of_a_schema_with_cross_minor_imports() {
    let fixtures = Path::new(env!("TYPEDEF")).join("fixtures");
    let mut library = SchemaLibrary::new([fixtures.clone()]);

    for name in ["ruler", "gauge", "fill"] {
        let history = library
            .load::<Schema>(&fixtures.join(name))
            .expect("the fixture loads");
        let version = history.latest().expect("a version");
        let module = SchemaModule::new(
            ModuleName::new(name),
            &version.definition,
            &version.additions,
            format!("{name} {}", version.version),
        )
        .with_codecs(CodecSet::new(["binary"]));
        let files = TsGenerator
            .generate_schema(&module, &create_options())
            .unwrap();

        create_fixture(name).assert_up_to_date(&files[0].text);
    }
}

#[test]
fn should_generate_the_binary_codec_of_a_schema_whose_names_shadow_locals_and_globals() {
    let fixtures = Path::new(env!("TYPEDEF")).join("fixtures");
    let history = SchemaLibrary::new([fixtures])
        .build_versions::<Schema>(
            "shadowing",
            &[(
                Version::new(1, 0),
                r"
                use ruler as reader;
                use gauge as writer;
                use fill as value;

                struct Map { rulers: list<reader.Ruler>, unit: reader.Unit = Inch }
                struct Uint8Array { data: bytes(1..), limit: f64(..=3.0) }
                struct Object { counts: record<string, u32> }
                struct Record { levels: record<value.Level, value.Task> = {} }
                struct RangeError extends reader.Ruler { reading: writer.Reading? }
                struct ReadonlyArray { level?: value.Level }
                enum ReadonlyMap { First, Last }
                enum Number { One }
                struct Bounds { lower: f64 = -1e999, upper: f64 = 1e999, sample: f64(..=1e999) }
                union Infinity {
                    Ruler(reader.Ruler),
                    Task { task: value.Task, position: ReadonlyMap = Last },
                }
                ",
            )],
        )
        .expect("the schema parses");
    let version = history.latest().expect("a version");
    let module = SchemaModule::new(
        ModuleName::new("shadowing"),
        &version.definition,
        &version.additions,
        "shadowing 1.0",
    )
    .with_codecs(CodecSet::new(["binary"]));
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    create_fixture("shadowing").assert_up_to_date(&files[0].text);
}
