use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::{DECLARATION_RENAMES, GeneratedFixture};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_rs::{RsGenerator, RsOptions};

fn create_fixture(name: &str) -> GeneratedFixture {
    GeneratedFixture::with_path(
        name,
        Path::new(env!("TYPECAST")).join(format!(
            "rs/typecast-json/tests/support/{name}.generated.rs"
        )),
        "UPDATE_RS",
        "typecast-json-rs",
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
    let files = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_codecs_of_types_named_like_prelude_and_runtime_items() {
    let fixture = create_fixture("collision");
    let schema = Schema::parse(&fixture.read_source()).unwrap();
    let module = SchemaModule::from_schema(
        ModuleName::new("collision"),
        &schema,
        "libs/typedef/fixtures/collision.schema",
    )
    .with_codecs(CodecSet::new(["binary", "json"]));
    let files = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_json_codec_with_minor_fills() {
    let folder = Path::new(env!("TYPEDEF")).join("fixtures/fill");
    let history = SchemaLibrary::new([folder.parent().expect("a fixture root").to_owned()])
        .load::<Schema>(&folder)
        .expect("the fill fixture loads");
    let version = history.latest().expect("a fill version");
    let module = SchemaModule::new(
        ModuleName::new("fill"),
        &version.definition,
        &version.additions,
        format!("fill {}", version.version),
    )
    .with_codecs(CodecSet::new(["json"]))
    .with_encoding_revision(version.encoding_revision);
    let files = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap();

    create_fixture("fill").assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_codecs_of_the_schemas_that_import_another() {
    let fixtures = Path::new(env!("TYPEDEF")).join("fixtures");
    let mut library = SchemaLibrary::new([fixtures.clone()]);
    let (both, json): (&[&str], &[&str]) = (&["binary", "json"], &["json"]);
    let targets = [
        ("limits", "limits", 1, both),
        ("screen", "screen", 1, both),
        ("panel", "panel", 1, json),
        ("ruler", "ruler", 1, both),
        ("gauge", "gauge", 1, both),
        ("migration", "migration", 2, both),
        ("migration_json", "migration", 2, json),
    ];

    for (name, folder, major, codecs) in targets {
        let history = library
            .load::<Schema>(&fixtures.join(folder))
            .expect("the fixture loads");
        let version = history
            .find_major(major)
            .expect("the fixture has the major")
            .latest();
        let module = SchemaModule::new(
            ModuleName::new(folder),
            &version.definition,
            &version.additions,
            format!("{folder} {}", version.version),
        )
        .with_codecs(CodecSet::new(codecs.iter().copied()))
        .with_encoding_revision(version.encoding_revision);
        let files = RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .unwrap();

        create_fixture(name).assert_up_to_date(&files[0].text);
    }
}
