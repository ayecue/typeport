use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary, Version};
use typedef_test_support::{DECLARATION_RENAMES, GeneratedFixture};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_ts::{TsGenerator, TsOptions};

fn create_options() -> TsOptions {
    TsOptions::default()
        .with_package("@typeport/typecast-json", "../src/index.js")
        .with_suffix(".generated")
}

fn create_fixture(name: &str) -> GeneratedFixture {
    GeneratedFixture::with_path(
        name,
        Path::new(env!("TYPECAST")).join(format!("ts/typecast-json/test/{name}.generated.ts")),
        "UPDATE_TS",
        "typecast-json-ts",
    )
}

#[test]
fn should_generate_the_json_codec_of_the_fixture() {
    let fixture = create_fixture("declarations");
    let schema = fixture.read_schema(DECLARATION_RENAMES);
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "libs/typedef/fixtures/declarations.schema",
    )
    .with_codecs(CodecSet::new(["json"]));
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_json_codec_of_empty_structs() {
    let schema = Schema::parse("struct Empty {} struct Derived extends Empty {}").unwrap();
    let module = SchemaModule::from_schema(ModuleName::new("empty"), &schema, "empty")
        .with_codecs(CodecSet::new(["json"]));
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    create_fixture("empty").assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_json_codec_of_the_schemas_that_import_another() {
    let fixtures = Path::new(env!("TYPEDEF")).join("fixtures");
    let mut library = SchemaLibrary::new([fixtures.clone()]);

    for name in ["limits", "screen", "panel", "ruler", "gauge", "fill"] {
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
        .with_codecs(CodecSet::new(["json"]));
        let files = TsGenerator
            .generate_schema(&module, &create_options())
            .unwrap();

        create_fixture(name).assert_up_to_date(&files[0].text);
    }
}

#[test]
fn should_generate_the_json_codec_of_a_schema_whose_names_shadow_locals_and_globals() {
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
    .with_codecs(CodecSet::new(["json"]));
    let files = TsGenerator
        .generate_schema(&module, &create_options())
        .unwrap();

    create_fixture("shadowing").assert_up_to_date(&files[0].text);
}
