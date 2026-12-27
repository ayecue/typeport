use typecast_binary_layout::EncodingRevisionError;
use typecast_module_rs::{CodecSet, ModuleError, RustSchemaModule};
use typedef_rs::ImportModuleTable;
use typedef_schema::Schema;
use typedef_test_support::{RustSource, SchemaFixture, TempRoot};

use crate::support::{ADDITIONS, Support};

#[test]
fn should_generate_plain_declarations_without_codecs_by_default() {
    let schema = SchemaFixture::parse("struct Point { x: u32, y: u32 }");
    let module = RustSchemaModule::new(&schema, &ADDITIONS, CodecSet::default());

    assert_eq!(
        CodecSet::default(),
        CodecSet {
            binary: false,
            json: false,
            termbase: false,
        }
    );

    let tokens = module.generate().expect("plain declarations generate");
    let compact = RustSource::compact(&tokens);

    assert!(compact.contains("pubstructPoint"));
    assert!(!compact.contains("typecast_binary"));
    assert!(!compact.contains("typecast_json"));
    assert!(!compact.contains("typecast_termbase"));
}

#[test]
fn should_emit_only_the_selected_codec_implementations_and_runtime_paths() {
    let schema = SchemaFixture::parse(
        "struct Point { x: u32, y: u32, label: string }\nenum Color { Red, Green }",
    );

    let all = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: true,
            json: true,
            termbase: true,
        },
    )
    .generate()
    .expect("all three codecs support the schema");
    let all_compact = RustSource::compact(&all);

    assert!(all_compact.contains("typecast_binary"));
    assert!(all_compact.contains("typecast_json"));
    assert!(all_compact.contains("typecast_termbase"));
    for codec in ["Binary", "Json", "Termbase"] {
        assert!(
            all_compact.contains(&format!("implEncode<{codec}>forPoint{{")),
            "{codec}"
        );
        assert!(
            all_compact.contains(&format!("implDecode<{codec}>forPoint{{")),
            "{codec}"
        );
    }

    let json_only = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: false,
            json: true,
            termbase: false,
        },
    )
    .generate()
    .expect("json generates");
    let json_compact = RustSource::compact(&json_only);

    assert!(json_compact.contains("typecast_json"));
    assert!(!json_compact.contains("typecast_binary"));
    assert!(!json_compact.contains("typecast_termbase"));
    assert!(json_compact.contains("implEncode<Json>forPoint{"));
    assert!(json_compact.contains("implDecode<Json>forColor{"));
}

#[test]
fn should_report_encoding_revision_errors_only_when_binary_is_selected() {
    let schema = SchemaFixture::parse("struct Point { x: u32 }");

    for revision in [1, 7, u32::MAX] {
        let error = RustSchemaModule::new(
            &schema,
            &ADDITIONS,
            CodecSet {
                binary: true,
                ..CodecSet::default()
            },
        )
        .with_encoding_revision(revision)
        .generate()
        .expect_err("an unsupported binary revision fails");

        assert_eq!(
            error,
            ModuleError::EncodingRevision(EncodingRevisionError { revision })
        );
        assert_eq!(
            error.to_string(),
            format!(
                "binary encoding revision {revision} is not supported; only revision 0 is available"
            )
        );
    }

    let json_with_revision = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: false,
            json: true,
            termbase: false,
        },
    )
    .with_encoding_revision(99)
    .generate()
    .expect("encoding revision is ignored without binary");

    assert!(RustSource::compact(&json_with_revision).contains("typecast_json"));
}

#[test]
fn should_report_the_optional_field_rejected_by_termbase() {
    let schema = SchemaFixture::parse("struct S { a?: u32 }");

    let error = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: false,
            json: false,
            termbase: true,
        },
    )
    .generate()
    .expect_err("termbase fails on optional field");

    assert!(matches!(error, ModuleError::Termbase(_)));
    assert_eq!(
        error.to_string(),
        "termbase doesn't support the optional field `S.a`"
    );
}

#[test]
fn should_prefer_encoding_revision_error_before_termbase_when_binary_fails_first() {
    let schema = SchemaFixture::parse("struct S { a?: u32 }");
    let error = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: true,
            json: false,
            termbase: true,
        },
    )
    .with_encoding_revision(2)
    .generate()
    .expect_err("binary layout fails before termbase");

    assert_eq!(
        error,
        ModuleError::EncodingRevision(EncodingRevisionError { revision: 2 })
    );
}

#[test]
fn should_map_imported_types_through_the_import_module_table() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("units", &[("1.0", "enum Unit { Meter, Foot }")]);

    let mut library = root.library();
    let schema = Schema::parse_in(
        "use units 1.0;\nstruct Measure { unit: Unit, value: f64 }",
        &mut library,
    )
    .expect("the schema with import parses");

    let imports =
        ImportModuleTable::new([(String::from("units"), Support::path("crate::units_module"))]);

    let plain = RustSchemaModule::new(&schema, &ADDITIONS, CodecSet::default())
        .generate()
        .expect("without imports map generates");

    assert!(RustSource::compact(&plain).contains("pubunit:Unit,"));

    let mapped = RustSchemaModule::new(&schema, &ADDITIONS, CodecSet::default())
        .with_imports(&imports)
        .generate()
        .expect("with imports map generates");

    assert!(
        RustSource::compact(&mapped).contains("pubunit:crate::units_module::Unit,"),
        "{mapped}"
    );

    let binary_mapped = RustSchemaModule::new(
        &schema,
        &ADDITIONS,
        CodecSet {
            binary: true,
            ..CodecSet::default()
        },
    )
    .with_imports(&imports)
    .generate()
    .expect("binary with imports map generates");

    let compact = RustSource::compact(&binary_mapped);

    assert!(compact.contains("pubunit:crate::units_module::Unit,"));
    assert!(compact.contains("implDecode<Binary>forMeasure{"));
    assert!(!compact.contains("implDecode<Binary>forUnit{"));
}
