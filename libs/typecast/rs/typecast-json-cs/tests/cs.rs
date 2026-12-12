use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::{DECLARATION_RENAMES, GeneratedFixture};
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};

fn create_fixture(name: &str, file: &str) -> GeneratedFixture {
    GeneratedFixture::with_path(
        name,
        Path::new(env!("TYPECAST"))
            .join(format!("dotnet/typecast-json/tests/Generated/{file}.g.cs")),
        "UPDATE_CS",
        "typecast-json-cs",
    )
}

#[test]
fn should_generate_the_json_codec_of_the_fixture() {
    let fixture = create_fixture("declarations", "Declarations");
    let schema = fixture.read_schema(DECLARATION_RENAMES);
    let module = SchemaModule::from_schema(
        ModuleName::new("declarations"),
        &schema,
        "libs/typedef/fixtures/declarations.schema",
    )
    .with_codecs(CodecSet::new(["json"]));
    let options = CsOptions::default().with_namespace("Typeport.Typecast.Json.Tests.{Name}");
    let files = CsGenerator.generate_schema(&module, &options).unwrap();

    fixture.assert_up_to_date(&files[0].text);
}

#[test]
fn should_generate_the_json_codec_of_the_schemas_that_import_another() {
    let fixtures = Path::new(env!("TYPEDEF")).join("fixtures");
    let mut library = SchemaLibrary::new([fixtures.clone()]);
    let options = CsOptions::default().with_namespace("Typeport.Typecast.Json.Tests.{Name}Schema");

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
        let file = CsGenerator
            .generate_schema(&module, &options)
            .unwrap()
            .remove(0);

        create_fixture(name, file.path.to_str().unwrap().trim_end_matches(".g.cs"))
            .assert_up_to_date(&file.text);
    }
}
