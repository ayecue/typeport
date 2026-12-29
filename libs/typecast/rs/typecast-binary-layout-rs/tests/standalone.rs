use std::panic::{AssertUnwindSafe, catch_unwind};

use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_rs::{BinaryTypeMapper, StandaloneBinaryCodec};
use typedef_rs::RuntimeImportTable;
use typedef_schema::{Schema, UTF16_LE_MARKER};
use typedef_test_support::{PanicMessage, RustSource, SchemaFixture, TempRoot};

use crate::support::{ADDITIONS, AppendCodec, TestCodec};

#[test]
fn should_require_codec_structs_for_standalone_codecs() {
    let schema = SchemaFixture::parse("struct S { a: u32 }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime);

    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = StandaloneBinaryCodec::new(&mapper);
    }))
    .expect_err("missing with_codec_structs panics");

    assert_eq!(
        PanicMessage::text(panic.as_ref()),
        "standalone codecs require BinaryTypeMapper::with_codec_structs"
    );
}

#[test]
fn should_compute_runtime_markers_from_append_support_utf16le_and_crate_name() {
    let utf8_schema = SchemaFixture::parse("struct S { s: string }");
    let utf16_schema = SchemaFixture::parse("struct S { s: string<utf16le> }");
    let utf8_layout = BinaryLayout::new(&utf8_schema, &ADDITIONS);
    let utf16_layout = BinaryLayout::new(&utf16_schema, &ADDITIONS);

    let runtime_plain = RuntimeImportTable::new();
    let mapper_plain =
        BinaryTypeMapper::new(&TestCodec, &utf16_layout, None, &runtime_plain).with_codec_structs();
    let standalone_plain = StandaloneBinaryCodec::new(&mapper_plain);

    assert_eq!(
        standalone_plain.runtime_marker("typecast_core"),
        Some(UTF16_LE_MARKER)
    );
    assert_eq!(
        standalone_plain.runtime_marker("test_wire"),
        Some(UTF16_LE_MARKER)
    );
    assert_eq!(standalone_plain.runtime_marker("unrelated"), None);
    assert_eq!(
        standalone_plain.list_runtime_crates(),
        ["typecast_core", "test_wire"]
    );

    let mapper_no_utf16 =
        BinaryTypeMapper::new(&TestCodec, &utf8_layout, None, &runtime_plain).with_codec_structs();
    let standalone_no_utf16 = StandaloneBinaryCodec::new(&mapper_no_utf16);

    assert_eq!(standalone_no_utf16.runtime_marker("typecast_core"), None);
    assert_eq!(standalone_no_utf16.runtime_marker("test_wire"), None);

    let runtime_append = RuntimeImportTable::new();
    let mapper_append = BinaryTypeMapper::new(&AppendCodec, &utf16_layout, None, &runtime_append)
        .with_codec_structs();
    let standalone_append = StandaloneBinaryCodec::new(&mapper_append);

    assert_eq!(
        standalone_append.runtime_marker("typecast_core"),
        Some("GENERATED_CODE_1_0")
    );
    assert_eq!(
        standalone_append.runtime_marker("test_wire_append"),
        Some("GENERATED_CODE_1_0")
    );
    assert_eq!(standalone_append.runtime_marker("test_wire"), None);
}

#[test]
fn should_list_declared_codec_reference_and_encoder_names_for_local_types_only() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("level", &[("1.0", "struct Limit { text: string }")]);

    let mut library = root.library();
    let schema = Schema::parse_in(
        "use level 1.0;\nstruct Plain { a: u32 }\nstruct Text { s: string }\nenum Color { A, B }\nunion U { One, Two(string) }",
        &mut library,
    )
    .expect("the schema parses");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    let plain_runtime = RuntimeImportTable::new();
    let plain_mapper =
        BinaryTypeMapper::new(&TestCodec, &layout, None, &plain_runtime).with_codec_structs();
    let plain_names = StandaloneBinaryCodec::new(&plain_mapper).list_declared_names();

    assert_eq!(
        plain_names,
        [
            "PlainCodec",
            "TextCodec",
            "TextRef",
            "ColorCodec",
            "UCodec",
            "URef",
        ]
    );

    let append_runtime = RuntimeImportTable::new();
    let append_mapper =
        BinaryTypeMapper::new(&AppendCodec, &layout, None, &append_runtime).with_codec_structs();
    let append_names = StandaloneBinaryCodec::new(&append_mapper).list_declared_names();

    assert_eq!(
        append_names,
        [
            "PlainCodec",
            "TextCodec",
            "TextRef",
            "ColorCodec",
            "UCodec",
            "URef",
            "CodecEncoder",
        ]
    );
}

#[test]
fn should_generate_standalone_module_items_with_append_or_writer_only_surface() {
    let schema = SchemaFixture::parse(
        "struct Plain { a: u32, b?: bool }\nstruct Text { s: string }\nenum Color { A, B }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    let writer_runtime = RuntimeImportTable::new();
    let writer_mapper =
        BinaryTypeMapper::new(&TestCodec, &layout, None, &writer_runtime).with_codec_structs();
    let writer_items =
        RustSource::compact(&StandaloneBinaryCodec::new(&writer_mapper).generate_module_items());

    assert!(writer_items.contains("pubfnencode("));
    assert!(!writer_items.contains("pubfnencode_append("));
    assert!(!writer_items.contains("structCodecEncoder"));
    assert!(writer_items.contains("pubfndecode_with_validation("));
    assert!(writer_items.contains("pubfndecode_ref("));

    let append_runtime = RuntimeImportTable::new();
    let append_mapper =
        BinaryTypeMapper::new(&AppendCodec, &layout, None, &append_runtime).with_codec_structs();
    let append_codec = StandaloneBinaryCodec::new(&append_mapper);
    let append_items = RustSource::compact(&append_codec.generate_module_items());

    assert!(append_items.contains("pubfnencode_append("));
    assert!(append_items.contains("structCodecEncoder"));
    assert!(append_items.contains("writer.append(self)"));

    let declaration = schema.find_declaration("Plain").expect("Plain");
    let type_items = RustSource::compact(&append_codec.generate_type_items(declaration));

    assert!(type_items.starts_with("pubstructPlainCodec;implPlainCodec{"));
    assert!(type_items.contains("writer.append(&CodecEncoder(value,Self::encode_append))"));
    assert!(type_items.contains("pubfnencode_append(value:&Plain,output:Append<'_>)"));
    assert!(type_items.contains("Ok(Plain{a:field_a,b:field_b})"));
    assert!(!type_items.contains("structCodecEncoder"));
    assert!(!type_items.contains("TextCodec"));
    assert!(!type_items.contains("ColorCodec"));
    assert!(append_items.contains(&type_items));
}

#[test]
fn should_emit_reference_type_declarations_only_for_non_plain_non_enum_types() {
    let schema = SchemaFixture::parse(
        "struct Plain { a: u32 }\nstruct Text { s: string }\nenum Color { A, B }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let runtime = RuntimeImportTable::new();
    let mapper = BinaryTypeMapper::new(&TestCodec, &layout, None, &runtime).with_codec_structs();
    let codec = StandaloneBinaryCodec::new(&mapper);

    let plain_text = RustSource::compact(
        &codec.generate_type_items(schema.find_declaration("Plain").expect("Plain")),
    );
    let text_text = RustSource::compact(
        &codec.generate_type_items(schema.find_declaration("Text").expect("Text")),
    );
    let enum_text = RustSource::compact(
        &codec.generate_type_items(schema.find_declaration("Color").expect("Color")),
    );

    assert!(!plain_text.contains("pubstructPlainRef"));
    assert!(text_text.contains("pubstructTextRef"));
    assert!(enum_text.contains("pubstructColorCodec;"));
    assert!(!enum_text.contains("pubstructColorRef"));
    assert!(plain_text.contains("decode_ref"));
}
