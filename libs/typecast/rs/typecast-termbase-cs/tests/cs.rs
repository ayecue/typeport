use std::path::Path;

use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{CodecSet, DefinitionGenerator, ModuleName, SchemaModule};
use typeport_generator_cs::{CsGenerator, CsOptions};

#[test]
fn should_generate_the_termbase_codec_of_the_fixtures() {
    let options =
        CsOptions::default().with_namespace("Typeport.Typecast.TestSupport.Termbase.{Name}Schema");

    for fixture in ["scene", "minors"] {
        let folder = Path::new(env!("TYPEPORT_TESTS"))
            .join("typecast/fixtures")
            .join(fixture);
        let history = SchemaLibrary::new([folder.clone()])
            .load::<Schema>(&folder)
            .expect("the fixture loads");
        let version = history.latest().expect("a version");
        let module = SchemaModule::new(
            ModuleName::new(fixture),
            &version.definition,
            &version.additions,
            format!("{fixture} {}", version.version),
        )
        .with_codecs(CodecSet::new(["termbase"]));
        let file = CsGenerator
            .generate_schema(&module, &options)
            .unwrap()
            .remove(0);

        GeneratedFixture::with_path(
            fixture,
            Path::new(env!("TYPECAST"))
                .join("dotnet/typecast-test-support/src/Generated/Termbase")
                .join(&file.path),
            "UPDATE_CS",
            "typecast-termbase-cs",
        )
        .assert_up_to_date(&file.text);
    }
}
