use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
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
