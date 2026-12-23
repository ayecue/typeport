use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::{DECLARATION_RENAMES, GeneratedFixture};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_rs::{RsGenerator, RsOptions};

fn create_fixture(name: &str) -> GeneratedFixture {
    GeneratedFixture::with_path(
        name,
        Path::new(env!("TYPECAST")).join(format!(
            "rs/typecast-binary/tests/support/{name}.generated.rs"
        )),
        "UPDATE_RS",
        "typecast-binary-rs",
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
        let files = RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .unwrap();

        fixture.assert_up_to_date(&files[0].text);
    }
}

#[test]
fn should_generate_the_binary_codec_with_minor_fills() {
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
    .with_codecs(CodecSet::new(["binary"]))
    .with_encoding_revision(version.encoding_revision);
    let files = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .unwrap();

    create_fixture("fill").assert_up_to_date(&files[0].text);
}
