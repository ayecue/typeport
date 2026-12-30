use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::DECLARATION_RENAMES;
use typeport_generator_core::{DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_rs::{RsGenerator, RsOptions};

use crate::support::BinaryFixture;
use crate::support::nested::NestedFixture;

#[test]
fn should_split_declarations_into_pure_definitions_and_standalone_binary_codecs() {
    for (name, renames, declaration) in [
        ("declarations", DECLARATION_RENAMES, "Scale"),
        ("strings", &[], "TextSample"),
    ] {
        let fixture = BinaryFixture::create(name);
        let schema = fixture.read_schema(renames);
        let module = SchemaModule::from_schema(
            ModuleName::new(name),
            &schema,
            format!("tests/typedef/fixtures/{name}.schema"),
        );

        let pure = RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .expect("pure schema generates")
            .remove(0);
        let codec = RsGenerator
            .generate_binary_codec(&module, "crate::definition", &RsOptions::default())
            .expect("standalone binary codec generates");

        assert!(!pure.text.contains("typecast_core"));
        assert!(!pure.text.contains("typecast_binary"));
        assert!(!pure.text.contains("BinaryReader"));
        assert!(!pure.text.contains("BinaryWriter"));

        assert!(codec.text.contains("typecast_core::GENERATED_CODE_1_0"));
        assert!(codec.text.contains("typecast_binary::GENERATED_CODE_1_0"));
        assert!(
            codec
                .text
                .contains(&format!("crate::definition::{declaration}"))
        );
        assert!(
            codec
                .text
                .contains(&format!("pub struct {declaration}Codec;"))
        );
        assert!(pure.text.contains(&format!("pub struct {declaration} {{")));
    }
}

#[test]
fn should_preserve_minor_fills_and_guards_in_standalone_binary_codecs() {
    let folder = Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures/fill");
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
    .with_encoding_revision(version.encoding_revision);

    let pure = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .expect("pure fill schema generates")
        .remove(0);
    let codec = RsGenerator
        .generate_binary_codec(&module, "crate::fill_types", &RsOptions::default())
        .expect("standalone fill codec generates");

    // The formatter wraps long guards.
    let unspaced_codec: String = codec.text.split_whitespace().collect();

    assert!(!pure.text.contains("typecast_binary"));
    assert!(unspaced_codec.contains("ifwriter.minor()>=1{"));
    assert!(unspaced_codec.contains("ifreader.minor()>=1{"));
    assert!(codec.text.contains("crate::fill_types::Level::Low => 1,"));
    assert!(codec.text.contains("pub struct LevelCodec;"));
}

#[test]
fn should_generate_the_nested_modules_that_the_binary_tests_compile() {
    let fixture = NestedFixture::load();
    let definition = fixture.generate_definition();

    assert!(!definition.contains("typecast_binary"));
    NestedFixture::assert_up_to_date("definition", &definition);
    NestedFixture::assert_up_to_date("codec", &fixture.generate_standalone_codec());
    NestedFixture::assert_up_to_date("integrated", &fixture.generate_integrated_codec());
}
