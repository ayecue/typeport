use std::path::Path;

use typecast_module_rs::ModuleError;
use typedef_schema::{Schema, VersionHistory};
use typedef_test_support::GeneratedFixture;
use typeport_generator_core::{
    CodecSet, DefinitionGenerator, GenerationError, ModuleName, SchemaModule,
};
use typeport_generator_rs::{RsGenerator, RsOptions};

#[test]
fn should_generate_the_termbase_codec_of_the_fixtures() {
    let support = Path::new(env!("TYPECAST")).join("rs/typecast-test-support/src/termbase");

    for name in ["minors", "scene"] {
        let history = VersionHistory::<Schema>::load(
            &Path::new(env!("TYPEPORT_TESTS"))
                .join("typecast/fixtures")
                .join(name),
        )
        .expect("the fixture loads");
        let version = history.latest().expect("the fixture has a version");
        let module = SchemaModule::new(
            ModuleName::new(name),
            &version.definition,
            &version.additions,
            format!("{name} {}", version.version),
        )
        .with_codecs(CodecSet::new(["termbase"]))
        .with_encoding_revision(version.encoding_revision);
        let file = RsGenerator
            .generate_schema(&module, &RsOptions::default())
            .expect("the schema generates")
            .remove(0);

        GeneratedFixture::with_path(
            name,
            support.join(format!("{name}.generated.rs")),
            "UPDATE_RS",
            "typecast-termbase-rs",
        )
        .assert_up_to_date(&file.text);
    }
}

#[test]
fn should_report_the_typed_error_of_a_type_termbase_lacks() {
    let schema = Schema::parse("struct Blob { data: bytes }").expect("the schema parses");
    let module = SchemaModule::from_schema(ModuleName::new("blob"), &schema, "blob")
        .with_codecs(CodecSet::new(["termbase"]));

    let error = RsGenerator
        .generate_schema(&module, &RsOptions::default())
        .expect_err("termbase has no bytes");

    let GenerationError::Generator(source) = &error else {
        panic!("the generator's typed error: {error:?}");
    };

    assert!(matches!(
        source.downcast_ref::<ModuleError>(),
        Some(ModuleError::Termbase(_))
    ));
    assert_eq!(
        error.to_string(),
        "termbase doesn't support the bytes of `Blob.data`"
    );
}
