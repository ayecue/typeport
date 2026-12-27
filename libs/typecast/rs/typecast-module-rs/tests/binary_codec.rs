use typecast_binary_layout::EncodingRevisionError;
use typecast_module_rs::{ModuleError, RustBinaryCodecModule};
use typedef_rs::ImportModuleTable;
use typedef_test_support::{RustSource, SchemaFixture, TempRoot};

use crate::support::{ADDITIONS, Support};

#[test]
fn should_generate_standalone_codec_structs_markers_and_type_module_references() {
    let schema = SchemaFixture::parse("struct Point { x: u32, y: u32 }\nenum Color { Red, Green }");
    let type_module = Support::path("my_crate::types");

    let tokens = RustBinaryCodecModule::new(&schema, &ADDITIONS, &type_module)
        .generate()
        .expect("standalone binary codecs generate");
    let compact = RustSource::compact(&tokens);

    let markers = compact
        .split(';')
        .filter_map(|statement| statement.strip_prefix("const_:()="))
        .collect::<Vec<_>>();

    assert_eq!(
        markers,
        [
            "typedef_core::GENERATED_CODE_0_1",
            "typecast_core::GENERATED_CODE_1_0",
            "typecast_binary::GENERATED_CODE_1_0",
        ]
    );

    assert!(compact.contains("pubstructPointCodec;"), "{compact}");
    assert!(compact.contains("pubstructColorCodec;"), "{compact}");
    assert!(
        compact.contains("pubfnencode_append(value:&my_crate::types::Point,output:Append<'_>)"),
        "{compact}"
    );
    assert!(
        compact.contains(
            "pubfndecode_ref(reader:&mutBinaryReader<'_>)->Result<my_crate::types::Point,"
        ),
        "{compact}"
    );
}

#[test]
fn should_report_unsupported_encoding_revision_in_standalone_module() {
    let schema = SchemaFixture::parse("struct Point { x: u32 }");
    let type_module = Support::path("types");

    let error = RustBinaryCodecModule::new(&schema, &ADDITIONS, &type_module)
        .with_encoding_revision(4)
        .generate()
        .expect_err("revision 4 is unsupported");

    assert_eq!(
        error,
        ModuleError::EncodingRevision(EncodingRevisionError { revision: 4 })
    );
    assert_eq!(
        error.to_string(),
        "binary encoding revision 4 is not supported; only revision 0 is available"
    );
}

#[test]
fn should_generate_standalone_binary_codecs_even_for_termbase_unsupported_fields() {
    let schema = SchemaFixture::parse("struct OptionalFields { a?: u32, b: string }");
    let type_module = Support::path("types");

    let tokens = RustBinaryCodecModule::new(&schema, &ADDITIONS, &type_module)
        .with_encoding_revision(0)
        .generate()
        .expect("binary layout supports optional fields");

    assert!(RustSource::compact(&tokens).contains("pubstructOptionalFieldsCodec;"));
}

#[test]
fn should_map_imported_types_in_standalone_codecs_with_imports_table() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("units", &[("1.0", "enum Unit { Meter, Foot }")]);

    let mut library = root.library();
    let schema = typedef_schema::Schema::parse_in(
        "use units 1.0;\nstruct Measure { unit: Unit }",
        &mut library,
    )
    .expect("the schema with import parses");
    let type_module = Support::path("types");
    let imports =
        ImportModuleTable::new([(String::from("units"), Support::path("crate::units_module"))]);

    let tokens = RustBinaryCodecModule::new(&schema, &ADDITIONS, &type_module)
        .with_imports(&imports)
        .generate()
        .expect("standalone with imports map generates");

    let compact = RustSource::compact(&tokens);

    assert!(compact.contains("crate::units_module::Unit"), "{compact}");
    assert!(compact.contains("pubstructMeasureCodec;"));
    assert!(!compact.contains("pubstructUnitCodec;"));
}
