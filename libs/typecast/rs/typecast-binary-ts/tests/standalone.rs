use std::path::Path;

use typedef_schema::{Schema, VersionHistory};
use typeport_generator_core::{ModuleName, SchemaModule};
use typeport_generator_ts::{TsGenerator, TsOptions};

#[test]
fn should_resolve_versioned_fields_and_fills_against_the_definition_module() {
    let history = VersionHistory::<Schema>::load(
        &Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures/fill"),
    )
    .expect("the fill schema loads");
    let version = history.latest().expect("the fill schema has a version");
    let module = SchemaModule::new(
        ModuleName::new("fill"),
        &version.definition,
        &version.additions,
        format!("fill {}", version.version),
    )
    .with_encoding_revision(version.encoding_revision);
    let file = TsGenerator
        .generate_binary_codec(&module, "./values.js", &TsOptions::default())
        .expect("the standalone codec generates");

    assert!(
        file.text
            .contains(r#"import * as definition from "./values.js""#)
    );
    assert!(file.text.contains("writer.minor >= 1"));
    assert!(file.text.contains("reader.minor >= 1"));
    assert!(file.text.contains("LevelCodec.write(writer, value.level)"));
    assert!(file.text.contains("LevelCodec.read(reader)"));
    assert!(file.text.contains("fieldLevel === definition.Level.Low"));
    assert!(file.text.contains("new definition.Task("));
}

#[test]
fn should_reject_an_unsupported_wire_encoding_revision() {
    let schema = Schema::parse("struct Header { length: u32 }").expect("the schema parses");
    let module = SchemaModule::from_schema(ModuleName::new("header"), &schema, "header")
        .with_encoding_revision(0);
    let error = TsGenerator
        .generate_binary_codec(&module, "./values.js", &TsOptions::default())
        .expect_err("the wire revision must be supported");

    assert!(error.to_string().contains("encoding revision 0"));
}
