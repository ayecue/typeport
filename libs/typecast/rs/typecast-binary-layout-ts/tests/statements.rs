use oxc_allocator::Allocator;
use typecast_binary_layout::{BinaryLayout, FlagWidth};
use typecast_binary_layout_ts::{BinaryLayoutCodec, BinaryStatementBuilder, Side};
use typedef_schema::{Schema, Version, VersionHistory};
use typedef_test_support::{SchemaFixture, TempRoot};
use typedef_ts::{RuntimeSymbol, Ts};

use crate::support::{ADDITIONS, ByteCodec, Support, WideCodec};

#[test]
fn should_create_version_guards_only_for_nonzero_minors_and_register_error_symbols() {
    let schema = SchemaFixture::parse("struct S {}");
    let layout = BinaryLayout::with_flag_width(
        &schema,
        &ADDITIONS,
        BinaryLayout::REVISION,
        FlagWidth::new(16),
    )
    .expect("a wide layout");
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &WideCodec, &layout);

    assert!(builder.create_version_guard(0).is_none());
    assert_eq!(ts.list_runtime_symbols().len(), 0);

    let guard = builder.create_version_guard(3).expect("a nonzero guard");

    assert_eq!(
        ts.print(vec![guard]),
        "if (writer.minor < 3) {\n  throw new EncodeError(EncodeFailure.Unavailable);\n}\n"
    );
    assert_eq!(
        ts.list_runtime_symbols(),
        [
            RuntimeSymbol::new_value("@test/wide", "EncodeError"),
            RuntimeSymbol::new_value("@test/wide", "EncodeFailure"),
        ]
    );
}

#[test]
fn should_wrap_fields_in_enter_and_exit_only_when_the_shape_has_requirements() {
    let schema = SchemaFixture::parse("struct S { a: string(1..=4), plain: string }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    let make_body = || {
        vec![ts.create_expression_statement(ts.create_method_call(
            ts.create_id("writer"),
            "writeU8",
            vec![ts.create_number_literal(1)],
        ))]
    };

    let constrained = SchemaFixture::field_shape(&schema, "S", "a");
    let reader_wrapped = builder.wrap_in_field(Side::Reader, 12, &constrained, make_body());

    assert_eq!(
        ts.print(reader_wrapped),
        "reader.enter(12);\nwriter.writeU8(1);\nreader.exit();\n"
    );

    let writer_wrapped = builder.wrap_in_field(Side::Writer, 0, &constrained, make_body());

    assert_eq!(
        ts.print(writer_wrapped),
        "writer.enter(0);\nwriter.writeU8(1);\nwriter.exit();\n"
    );

    let plain = SchemaFixture::field_shape(&schema, "S", "plain");
    let unwrapped = builder.wrap_in_field(Side::Reader, 5, &plain, make_body());

    assert_eq!(ts.print(unwrapped), "writer.writeU8(1);\n");
    assert!(builder.requires(&constrained));
    assert!(!builder.requires(&plain));
}

#[test]
fn should_wrap_item_loops_with_advance_only_when_validating() {
    let schema = SchemaFixture::parse("struct S {}");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    let make_body = || {
        vec![ts.create_expression_statement(ts.create_method_call(
            ts.create_id("out"),
            "push",
            vec![ts.create_id("item")],
        ))]
    };

    let plain = builder.create_item_loop(Side::Reader, false, make_body(), |body| {
        ts.create_for_of("item", ts.create_id("items"), body)
    });

    assert_eq!(
        ts.print(plain),
        "for (const item of items) {\n  out.push(item);\n}\n"
    );

    let validating = builder.create_item_loop(Side::Writer, true, make_body(), |body| {
        ts.create_for_of("item", ts.create_id("items"), body)
    });

    assert_eq!(
        ts.print(validating),
        "writer.enter(-1);\nfor (const item of items) {\n  writer.advance();\n  out.push(item);\n}\nwriter.exit();\n"
    );
}

#[test]
fn should_wrap_imported_fields_in_enter_import_minor_and_track_local_numbering() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema(
        "level",
        &[
            ("1.0", "struct Limit { a: u8 }"),
            ("1.1", "struct Limit { a: u8, b: u8 = 1 }"),
        ],
    );

    let versions = root
        .library()
        .build_versions::<Schema>(
            "settings",
            &[
                (
                    Version::new(1, 0),
                    "use level 1.0;\nstruct S { limit: Limit, local: Local }\nstruct Local { x: u8 }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0;\nstruct S { limit: Limit, local: Local }\nstruct Local { x: u8 }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1;\nstruct S { limit: Limit, local: Local }\nstruct Local { x: u8 }",
                ),
            ],
        )
        .expect("the importer versions build");
    let latest = versions.latest().expect("a latest version");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    let limit_ty = SchemaFixture::field_type(&latest.definition, "S", "limit");
    let local_ty = SchemaFixture::field_type(&latest.definition, "S", "local");
    let body = || {
        vec![ts.create_expression_statement(ts.create_method_call(
            ts.create_id("writer"),
            "writeU8",
            vec![ts.create_number_literal(5)],
        ))]
    };

    let first = builder.wrap_at_import_minor(Side::Writer, &limit_ty, body());

    assert_eq!(
        ts.print(first),
        "const importerMinor0 = writer.enterImportMinor([\n  0,\n  0,\n  1\n]);\nwriter.writeU8(5);\nwriter.minor = importerMinor0;\n"
    );

    let second = builder.wrap_at_import_minor(Side::Reader, &limit_ty, body());

    assert_eq!(
        ts.print(second),
        "const importerMinor1 = reader.enterImportMinor([\n  0,\n  0,\n  1\n]);\nwriter.writeU8(5);\nreader.minor = importerMinor1;\n"
    );

    let local = builder.wrap_at_import_minor(Side::Writer, &local_ty, body());

    assert_eq!(ts.print(local), "writer.writeU8(5);\n");

    builder.reset_locals();

    let after_reset = builder.wrap_at_import_minor(Side::Reader, &limit_ty, body());

    assert_eq!(
        ts.print(after_reset),
        "const importerMinor0 = reader.enterImportMinor([\n  0,\n  0,\n  1\n]);\nwriter.writeU8(5);\nreader.minor = importerMinor0;\n"
    );
}

#[test]
fn should_read_expressions_for_scalars_nullable_and_declared_types_and_reject_containers() {
    let schema = SchemaFixture::parse(
        "struct Point { x: u32 } struct S { a: bool, b: char, s: string, u: string<utf16le>(1..=3), bytes: bytes(2..=8), n: u8(..=10), big: u64(0..=100), p: Point, ns: string?, nl: list<string>?, list: list<u8>, map: record<string, u32> }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    for (field, expected) in [
        ("a", "reader.readBool()"),
        ("b", "reader.readChar()"),
        ("s", "reader.readString()"),
        (
            "u",
            "reader.readValidatedUtf16LeWithUnits(reader.readU8(), 1, 3)",
        ),
        (
            "bytes",
            "reader.readValidatedBytesWithLength(reader.readU8() + 2, 2, 8)",
        ),
        ("n", "reader.validateRange(reader.readU8(), -Infinity, 10)"),
        (
            "big",
            "reader.validateRange(BigInt(reader.readU8()), 0n, 100n)",
        ),
        ("p", "Point.read(reader)"),
        ("ns", "reader.readBool() ? reader.readString() : null"),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);
        let expression = builder
            .read_expression(&shape)
            .unwrap_or_else(|| panic!("{field} has a direct read expression"));

        assert_eq!(
            Support::render_expression(&ts, expression),
            expected,
            "{field}"
        );
    }

    for field in ["list", "map", "nl"] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        assert!(builder.read_expression(&shape).is_none(), "{field}");
    }
}

#[test]
fn should_write_values_with_codec_methods_validated_lengths_and_object_or_map_records() {
    let schema = SchemaFixture::parse(
        "struct Child { v: u32 }\nenum Kind { A, B }\nstruct S { s: string<utf16le>(1..=2), b: bytes(1..=3), c: Child?, k: Kind, items: list<string(1..)>, bounded_list: list<u32>(1..=3), map: record<string, u32>, dict: record<Kind, u32> }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    let write = |field: &str, value: &str| {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        ts.print(builder.write_value(&shape, value))
    };

    assert_eq!(
        write("s", "text"),
        "const len0 = text.length;\nwriter.writeU8(len0);\nwriter.writeValidatedUtf16LeBody(text, 1, 2);\n"
    );
    assert!(write("b", "data").contains("writer.validateLength("));
    assert!(write("b", "data").contains("writer.writeRaw("));
    assert_eq!(write("k", "kind"), "Kind.write(writer, kind);\n");

    let nullable = write("c", "child");

    assert!(
        nullable.contains("writer.writePresenceFlag(0);"),
        "{nullable}"
    );
    assert!(
        nullable.contains("writer.writePresenceFlag(1);"),
        "{nullable}"
    );
    assert!(nullable.contains("const value"), "{nullable}");

    let list = write("items", "itemsArg");

    assert!(list.contains("writer.enter(-1);"), "{list}");
    assert!(list.contains("writer.advance();"), "{list}");
    assert!(list.contains("writer.writeLength("), "{list}");
    assert!(list.contains("writer.exit();"), "{list}");

    builder.reset_locals();

    let bounded_list = write("bounded_list", "numbers");

    assert!(
        bounded_list.contains("writer.validateLength(len1, 1, 3);"),
        "{bounded_list}"
    );
    assert!(
        bounded_list.contains("writer.writeU8(len1 - 1);"),
        "{bounded_list}"
    );
    assert!(!bounded_list.contains("writer.enter("), "{bounded_list}");

    let map = write("map", "mapArg");

    assert!(map.contains("Object.keys(record"), "{map}");
    assert!(map.contains(".length"), "{map}");
    assert!(!map.contains(".get("), "{map}");
    assert!(map.contains("writer.writeLength("), "{map}");

    let dict = write("dict", "dictArg");

    assert!(dict.contains(".size"), "{dict}");
    assert!(dict.contains(".get("), "{dict}");
    assert!(!dict.contains("Object.keys"), "{dict}");
}

#[test]
fn should_read_values_with_validated_item_loops_object_or_map_targets_and_reset_locals() {
    let schema = SchemaFixture::parse(
        "enum Kind { A, B }\nstruct S { plain: list<u32>, bounded: list<u32(1..=9)>, scalar: u32, obj: record<string, u32>, dict: record<Kind, u32> }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    let plain_shape = SchemaFixture::field_shape(&schema, "S", "plain");
    let bounded_shape = SchemaFixture::field_shape(&schema, "S", "bounded");
    let scalar_shape = SchemaFixture::field_shape(&schema, "S", "scalar");
    let obj_shape = SchemaFixture::field_shape(&schema, "S", "obj");
    let dict_shape = SchemaFixture::field_shape(&schema, "S", "dict");

    builder.reset_locals();

    let plain = ts.print(builder.read_value(&plain_shape, "out"));

    assert_eq!(
        plain,
        concat!(
            "const out: number[] = [];\n",
            "for (let count0 = reader.readLength(); count0 > 0; count0--) {\n",
            "  out.push(reader.readU32());\n",
            "}\n",
        )
    );

    builder.reset_locals();

    let bounded = ts.print(builder.read_value(&bounded_shape, "boundedOut"));

    assert_eq!(
        bounded,
        concat!(
            "const boundedOut: number[] = [];\n",
            "reader.enter(-1);\n",
            "for (let count0 = reader.readLength(); count0 > 0; count0--) {\n",
            "  reader.advance();\n",
            "  boundedOut.push(reader.validateRange(reader.readU8() + 1, 1, 9));\n",
            "}\n",
            "reader.exit();\n",
        )
    );

    builder.reset_locals();

    let obj = ts.print(builder.read_value(&obj_shape, "objOut"));

    assert_eq!(
        obj,
        concat!(
            "const objOut: Record<string, number> = {};\n",
            "for (let count0 = reader.readLength(); count0 > 0; count0--) {\n",
            "  const key1 = reader.readString();\n",
            "  const item2 = reader.readU32();\n",
            "  CustomReader.setObjectProperty(objOut, key1, item2);\n",
            "}\n",
        )
    );

    builder.reset_locals();

    let dict = ts.print(builder.read_value(&dict_shape, "dictOut"));

    assert_eq!(
        dict,
        concat!(
            "const dictOut: Map<Kind, number> = new Map();\n",
            "for (let count0 = reader.readLength(); count0 > 0; count0--) {\n",
            "  const key1 = Kind.read(reader);\n",
            "  const item2 = reader.readU32();\n",
            "  dictOut.set(key1, item2);\n",
            "}\n",
        )
    );

    let scalar = builder.read_value(&scalar_shape, "single");

    assert_eq!(ts.print(scalar), "const single = reader.readU32();\n");

    builder.reset_locals();

    let after_reset = ts.print(builder.read_value(&plain_shape, "again"));

    assert_eq!(
        after_reset,
        concat!(
            "const again: number[] = [];\n",
            "for (let count0 = reader.readLength(); count0 > 0; count0--) {\n",
            "  again.push(reader.readU32());\n",
            "}\n",
        )
    );
}

#[test]
fn should_emit_local_validation_positions_for_external_subset_fields() {
    let schema =
        SchemaFixture::parse("struct S { first: u32, b: string(1..=3), c: string(2..=6) }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let b = SchemaFixture::field(&schema, "S", "b");
    let c = SchemaFixture::field(&schema, "S", "c");
    let subset = layout.plan_fields(&[c, b]);

    let write_text = ts.print(builder.write_fields(&subset, "body"));

    assert!(write_text.contains("writer.enter(0);\n"), "{write_text}");
    assert!(write_text.contains("writer.enter(1);\n"), "{write_text}");
    assert!(
        write_text.contains("writer.writeValidatedUtf8Bytes(bytes0, 1, 3);\n"),
        "{write_text}"
    );
    assert!(
        write_text.contains("writer.writeValidatedUtf8Bytes(bytes2, 2, 6);\n"),
        "{write_text}"
    );

    builder.reset_locals();

    let (read_statements, bindings) = builder.read_fields(&subset);

    assert_eq!(
        ts.print(read_statements),
        concat!(
            "reader.enter(0);\n",
            "const fieldB = reader.readValidatedStringWithLength(reader.readU8() + 1, 1, 3);\n",
            "reader.exit();\n",
            "reader.enter(1);\n",
            "const fieldC = reader.readValidatedStringWithLength(reader.readU8() + 2, 2, 6);\n",
            "reader.exit();\n",
        )
    );
    assert_eq!(
        bindings
            .iter()
            .map(|binding| (binding.property.as_str(), binding.local.as_str()))
            .collect::<Vec<_>>(),
        [("b", "fieldB"), ("c", "fieldC")]
    );
}

#[test]
fn should_expose_layout_codec_and_ts_references() {
    let schema = SchemaFixture::parse("struct S {}");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);

    assert!(std::ptr::eq(builder.layout(), std::ptr::from_ref(&layout)));
    assert!(std::ptr::eq(builder.ts(), std::ptr::from_ref(&ts)));
    assert!(std::ptr::eq(
        builder.codec(),
        std::ptr::from_ref(&ByteCodec as &dyn BinaryLayoutCodec)
    ));
}

#[test]
fn should_guard_later_minor_blocks_in_write_fields_and_default_absent_blocks_in_read_fields() {
    let versions = VersionHistory::<Schema>::from_sources(
        "blocks",
        &[
            (Version::new(1, 0), "struct S { flag: bool, count: u32 }"),
            (
                Version::new(1, 1),
                "struct S { flag: bool, count: u32, extra: u32 = 12 }",
            ),
        ],
    )
    .expect("the versions build");
    let latest = versions.latest().expect("a latest version");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let builder = BinaryStatementBuilder::new(&ts, &ByteCodec, &layout);
    let fields = Support::struct_fields(&layout, "S");

    let write_text = ts.print(builder.write_fields(fields, "body"));

    assert!(
        write_text.starts_with("writer.writeFlagsUnit("),
        "{write_text}"
    );
    assert!(
        write_text.contains("if (writer.minor >= 1) {\n  writer.writeU32(body.extra);\n}"),
        "{write_text}"
    );
    assert!(!write_text.contains("writeBool"), "{write_text}");

    let (read_statements, bindings) = builder.read_fields(fields);
    let read_text = ts.print(read_statements);

    assert!(
        read_text.contains("let fieldExtra: number = 12;\nif (reader.minor >= 1) {"),
        "{read_text}"
    );
    assert_eq!(
        bindings
            .iter()
            .map(|binding| binding.property.as_str())
            .collect::<Vec<_>>(),
        ["flag", "count", "extra"]
    );
}
