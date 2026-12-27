use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::DECLARATION_RENAMES;
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};

use crate::support::BinaryFixture;

#[test]
fn should_generate_the_binary_codec_of_the_fixture() {
    for (name, file, renames) in [
        ("declarations", "Declarations", DECLARATION_RENAMES),
        ("strings", "Strings", &[]),
    ] {
        let fixture = BinaryFixture::create(name, file);
        let schema = fixture.read_schema(renames);
        let module = SchemaModule::from_schema(
            ModuleName::new(name),
            &schema,
            format!("tests/typedef/fixtures/{name}.schema"),
        )
        .with_codecs(CodecSet::new(["binary"]));
        let options =
            CsOptions::default().with_namespace("Typeport.Typecast.TestSupport.Binary.{Name}");
        let files = CsGenerator.generate_schema(&module, &options).unwrap();

        fixture.assert_up_to_date(&files[0].text);
    }
}

#[test]
fn should_generate_the_binary_codec_of_a_schema_with_cross_minor_imports() {
    let fixtures = Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures");
    let mut library = SchemaLibrary::new([fixtures.clone()]);
    let options =
        CsOptions::default().with_namespace("Typeport.Typecast.TestSupport.Binary.{Name}Schema");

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
        let file = CsGenerator
            .generate_schema(&module, &options)
            .unwrap()
            .remove(0);

        BinaryFixture::create(name, file.path.to_str().unwrap().trim_end_matches(".g.cs"))
            .assert_up_to_date(&file.text);
    }
}
