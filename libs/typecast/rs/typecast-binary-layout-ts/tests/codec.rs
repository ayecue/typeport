use std::panic::{AssertUnwindSafe, catch_unwind};

use oxc_allocator::Allocator;
use typecast_binary_layout::{BinaryLayout, FlagWidth};
use typecast_binary_layout_ts::{BinaryCodec, BinaryMemberBuilder, BinaryStatementBuilder};
use typedef_schema::{TypeKind, Version, VersionHistory};
use typedef_test_support::{PanicMessage, SchemaFixture};
use typedef_ts::{BODY_SYMBOL, RuntimeSymbol, Ts, TsCodec};

use crate::support::{ADDITIONS, ByteCodec, Support};

#[test]
fn should_panic_when_layout_and_codec_flag_widths_disagree() {
    let schema = SchemaFixture::parse("struct S { a: bool }");
    let layout = BinaryLayout::with_flag_width(
        &schema,
        &ADDITIONS,
        BinaryLayout::REVISION,
        FlagWidth::new(16),
    )
    .expect("a wide layout");
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);

    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    }))
    .expect_err("mismatched flag widths panic");

    let text = PanicMessage::text(panic.as_ref());

    assert!(
        text.contains("the layout has the codec's flag width"),
        "{text}"
    );
}

#[test]
fn should_skip_body_binding_for_empty_member_writes_and_return_without_object_for_empty_reads() {
    let schema = SchemaFixture::parse("struct Empty {}");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let fields = Support::struct_fields(&layout, "Empty");

    let make_header = || {
        vec![ts.create_expression_statement(ts.create_method_call(
            ts.create_id("writer"),
            "writeU32",
            vec![ts.create_number_literal(7)],
        ))]
    };
    let plain_write = BinaryMemberBuilder::new(&builder, fields, "Empty".to_owned())
        .generate_write(false, make_header());
    let plain_text = Support::render_members(&ts, "Empty", vec![plain_write]);

    assert_eq!(
        plain_text,
        "export class Empty {\n  write(writer: CustomWriter): void {\n    writer.writeU32(7);\n  }\n}\n"
    );

    let override_write = BinaryMemberBuilder::new(&builder, fields, "Empty".to_owned())
        .generate_write(true, make_header());
    let override_text = Support::render_members(&ts, "Empty", vec![override_write]);

    assert_eq!(
        override_text,
        "export class Empty {\n  override write(writer: CustomWriter): void {\n    writer.writeU32(7);\n  }\n}\n"
    );

    let read = BinaryMemberBuilder::new(&builder, fields, "Empty".to_owned()).generate_read();
    let read_text = Support::render_members(&ts, "Empty", vec![read]);

    assert_eq!(
        read_text,
        "export class Empty {\n  static read(reader: CustomReader): Empty {\n    return new Empty();\n  }\n}\n"
    );
}

#[test]
fn should_write_struct_members_with_custom_flag_method_and_field_bindings() {
    let schema = SchemaFixture::parse("struct Point { x: u32, flag: bool, user_name?: string }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let declaration = schema.find_declaration("Point").expect("Point");

    let members = codec.generate_struct_members(declaration);
    let text = Support::render_members(&ts, "Point", members);

    assert_eq!(
        text,
        concat!(
            "export class Point {\n",
            "  write(writer: CustomWriter): void {\n",
            "    const body = this[BODY];\n",
            "    writer.writeFlagsUnit((body.flag ? 1 : 0) | (body.userName !== undefined ? 2 : 0));\n",
            "    writer.writeU32(body.x);\n",
            "    if (body.userName !== undefined) {\n",
            "      writer.writeString(body.userName);\n",
            "    }\n",
            "  }\n",
            "  static read(reader: CustomReader): Point {\n",
            "    const flags0 = reader.readFlags(3);\n",
            "    const fieldFlag = (flags0 & 1) !== 0;\n",
            "    const fieldX = reader.readU32();\n",
            "    const fieldUserName = (flags0 & 2) !== 0 ? reader.readString() : undefined;\n",
            "    return new Point({\n",
            "      flag: fieldFlag,\n",
            "      x: fieldX,\n",
            "      userName: fieldUserName\n",
            "    });\n",
            "  }\n",
            "}\n",
        )
    );
    assert_eq!(
        ts.list_runtime_symbols(),
        [
            BODY_SYMBOL,
            RuntimeSymbol::new_value("@test/custom-binary", "CustomWriter"),
            RuntimeSymbol::new_value("@test/custom-binary", "CustomReader"),
        ]
    );
}

#[test]
fn should_generate_union_abstract_write_and_variant_specific_members() {
    let schema = SchemaFixture::parse("union U { None, Num(u32), Pair { a: u32, b: bool } }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let union = schema.find_declaration("U").expect("U");

    let union_members = codec.generate_union_members(union);

    assert_eq!(union_members.len(), 2);

    let union_text = Support::render_members(&ts, "U", union_members);

    assert!(
        union_text.contains("abstract write(writer: CustomWriter): void;"),
        "{union_text}"
    );
    assert!(union_text.contains("no variant "), "{union_text}");
    assert!(union_text.contains("RangeError"), "{union_text}");

    let TypeKind::Union(variants) = &union.kind else {
        panic!("a union");
    };

    let none_members = codec.generate_variant_members(union, &variants[0]);
    let none_text = Support::render_members(&ts, "None", none_members);

    assert!(none_text.contains("writer.writeU8(0);"), "{none_text}");
    assert!(none_text.contains("return new U.None();"), "{none_text}");
    assert!(
        none_text.contains("override write(writer: CustomWriter): void"),
        "{none_text}"
    );

    let num_members = codec.generate_variant_members(union, &variants[1]);
    let num_text = Support::render_members(&ts, "Num", num_members);

    assert!(num_text.contains("writer.writeU8(1);"), "{num_text}");
    assert!(num_text.contains("return new U.Num("), "{num_text}");

    let pair_members = codec.generate_variant_members(union, &variants[2]);
    let pair_text = Support::render_members(&ts, "Pair", pair_members);

    assert!(pair_text.contains("writer.writeU8(2);"), "{pair_text}");
    assert!(pair_text.contains("return new U.Pair("), "{pair_text}");
    assert!(
        pair_text.contains("override write(writer: CustomWriter): void {"),
        "{pair_text}"
    );
}

#[test]
fn should_guard_later_minor_variants_and_members_on_write_only() {
    let versions = VersionHistory::<typedef_schema::Schema>::from_sources(
        "guards",
        &[
            (Version::new(1, 0), "enum E { A, B }\nunion U { One }"),
            (
                Version::new(1, 1),
                "enum E { A, B, C }\nunion U { One, Two(u32) }",
            ),
        ],
    )
    .expect("the versions build");
    let latest = versions.latest().expect("a latest version");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);

    let union = latest.definition.find_declaration("U").expect("U");
    let TypeKind::Union(variants) = &union.kind else {
        panic!("a union");
    };

    let one_text = Support::render_members(
        &ts,
        "One",
        codec.generate_variant_members(union, &variants[0]),
    );
    let two_text = Support::render_members(
        &ts,
        "Two",
        codec.generate_variant_members(union, &variants[1]),
    );

    assert!(one_text.contains("if (writer.minor < 1)"), "{one_text}");
    assert!(two_text.contains("if (writer.minor < 1)"), "{two_text}");
    assert!(two_text.contains("EncodeFailure.Unavailable"), "{two_text}");
    assert!(two_text.contains("writer.writeU8("), "{two_text}");

    let enum_text = ts.print(
        codec.generate_enumeration_functions(latest.definition.find_declaration("E").expect("E")),
    );

    assert!(enum_text.contains("export function write("), "{enum_text}");
    assert!(enum_text.contains("export function read("), "{enum_text}");
    assert!(enum_text.contains("if (ordinal >= 3)"), "{enum_text}");
    assert!(enum_text.contains("if (value === E.C)"), "{enum_text}");
    assert!(!enum_text.contains("if (value === E.A)"), "{enum_text}");
    assert!(!enum_text.contains("if (value === E.B)"), "{enum_text}");
    assert!(enum_text.contains("writer.minor < 1"), "{enum_text}");
    assert!(!enum_text.contains("reader.minor"), "{enum_text}");
    assert!(!two_text.contains("reader.minor"), "{two_text}");
}

#[test]
fn should_check_unknown_enumeration_values_by_switch_for_non_positional_values() {
    let schema = SchemaFixture::parse("enum Sparse { Low = 3, High = 40 }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);

    let text = ts.print(
        codec.generate_enumeration_functions(schema.find_declaration("Sparse").expect("Sparse")),
    );

    assert!(text.contains("case Sparse.Low:"), "{text}");
    assert!(text.contains("case Sparse.High:"), "{text}");
    assert!(text.contains("case 0: return Sparse.Low;"), "{text}");
    assert!(text.contains("case 1: return Sparse.High;"), "{text}");
    assert!(!text.contains("writer.minor <"), "{text}");
}
