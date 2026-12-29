use oxc_allocator::Allocator;
use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_ts::BinaryCodec;
use typedef_schema::{Schema, SchemaLibrary};
use typedef_test_support::{SchemaFixture, TempRoot};
use typedef_ts::{RuntimeSymbol, Ts};

use crate::support::{ADDITIONS, ByteCodec};

#[test]
fn should_reject_standalone_codecs_for_schemas_with_imports_or_unions() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("base", &[("1.0", "struct Base { x: u32 }")]);

    let mut library: SchemaLibrary = root.library();
    let imported = Schema::parse_in(
        "use base 1.0;\nunion U { A }\nstruct S { b: Base }",
        &mut library,
    )
    .expect("the imported schema parses");
    let imported_layout = BinaryLayout::new(&imported, &ADDITIONS);

    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let error = BinaryCodec::generate_standalone(&ts, &ByteCodec, &imported_layout, "./base.js")
        .expect_err("imported schemas are rejected");

    assert_eq!(
        error,
        "standalone binary codecs require a schema without imports"
    );

    let union_schema = SchemaFixture::parse("union Wire { None, Value(u32) }");
    let union_layout = BinaryLayout::new(&union_schema, &ADDITIONS);
    let union_error =
        BinaryCodec::generate_standalone(&ts, &ByteCodec, &union_layout, "./types.js")
            .expect_err("unions are rejected");

    assert_eq!(
        union_error,
        "standalone binary codecs do not support union `Wire`"
    );
}

#[test]
fn should_generate_standalone_codec_classes_with_definition_import_patterns_and_local_codec_calls()
{
    let schema = SchemaFixture::parse(
        r#"struct Inner { v: u32 } enum Color { Red, Blue } struct Order { id: u32, inner: Inner, color: Color, tag: string(match "[a-z]+"), ok: bool }"#,
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);

    let statements =
        BinaryCodec::generate_standalone(&ts, &ByteCodec, &layout, "../types/order-types.js")
            .expect("standalone structs and enums generate");

    let text = ts.print(statements);

    assert!(
        text.starts_with("import * as definition from \"../types/order-types.js\";\n"),
        "{text}"
    );
    assert!(text.contains("export class InnerCodec"), "{text}");
    assert!(text.contains("export class ColorCodec"), "{text}");
    assert!(text.contains("export class OrderCodec"), "{text}");
    assert!(
        text.contains("static write(writer: CustomWriter, value: definition.Order): void"),
        "{text}"
    );
    assert!(
        text.contains("static read(reader: CustomReader): definition.Order"),
        "{text}"
    );
    assert!(
        text.contains("InnerCodec.write(writer, value.inner);"),
        "{text}"
    );
    assert!(
        text.contains("ColorCodec.write(writer, value.color);"),
        "{text}"
    );
    assert!(
        text.contains("const fieldInner = InnerCodec.read(reader);"),
        "{text}"
    );
    assert!(
        text.contains("const fieldColor = ColorCodec.read(reader);"),
        "{text}"
    );

    let pattern_pos = text.find("const PATTERN_0").expect("a pattern const");
    let first_class_pos = text.find("export class").expect("a codec class");

    assert!(pattern_pos < first_class_pos, "{text}");

    let symbols = ts.list_runtime_symbols();

    assert!(symbols.contains(&RuntimeSymbol::new_value(
        "@test/custom-binary",
        "CustomReader"
    )));
    assert!(symbols.contains(&RuntimeSymbol::new_value(
        "@test/custom-binary",
        "CustomWriter"
    )));
}

#[test]
fn should_reference_definition_namespace_types_in_standalone_read_and_write_signatures() {
    let schema = SchemaFixture::parse("struct Packet { bytes: bytes(1..=4), name: string }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);

    let statements = BinaryCodec::generate_standalone(&ts, &ByteCodec, &layout, "./defs")
        .expect("packet standalone codec generates");
    let text = ts.print(statements);

    assert!(text.contains("value: definition.Packet"), "{text}");
    assert!(
        text.contains("reader.readValidatedBytesWithLength(reader.readU8() + 1, 1, 4)"),
        "{text}"
    );
    assert!(text.contains("new definition.Packet("), "{text}");
}
