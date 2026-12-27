use std::panic::{AssertUnwindSafe, catch_unwind};

use typecast_binary_layout::{BinaryLayout, Bit, FieldValue};
use typecast_binary_layout_cs::{BinaryLayoutCodec, BinaryStatementBuilder, Property};
use typedef_cs::{CsCode, CsOwner, PropertyForm};
use typedef_schema::{Schema, Version, VersionHistory};
use typedef_test_support::{PanicMessage, SchemaFixture, TempRoot};

use crate::support::{ByteCodec, Support, WideCodec};

#[test]
fn should_panic_when_codec_and_layout_flag_widths_differ() {
    let schema = SchemaFixture::parse("struct S { a: bool }");
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);

    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = BinaryStatementBuilder::new(&WideCodec, &layout);
    }))
    .expect_err("flag width mismatch panics");

    let text = PanicMessage::text(panic.as_ref());

    assert!(
        text.contains("the layout has the codec's flag width"),
        "{text}"
    );
}

#[test]
fn should_write_scalar_string_bytes_declared_and_range_checked_values() {
    let schema = SchemaFixture::parse(
        "struct Child { v: u32 }\nenum Kind { A, B }\nstruct S { b: bool, c: char, s: string, u: string<utf16le>, vs: string(1..=4), by: bytes, vb: bytes(2..), n: u32, small: u8(..=5), big: u64(1..=9), child: Child, kind: Kind }",
    );
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    for (field, value, expected) in [
        ("b", "flag", "writer.WriteBool(flag);\n"),
        ("c", "ch", "writer.WriteChar(ch);\n"),
        ("s", "text", "writer.WriteString(text);\n"),
        ("u", "text", "writer.WriteUtf16Le(text);\n"),
        (
            "vs",
            "text",
            "writer.WriteValidatedString(text, 1L, 4L, null);\n",
        ),
        ("by", "data", "writer.WriteBytes(data);\n"),
        (
            "vb",
            "data",
            "writer.WriteValidatedBytes(data, 2L, long.MaxValue);\n",
        ),
        ("n", "count", "writer.WriteU32(count);\n"),
        (
            "small",
            "n",
            "writer.WriteU8((byte)writer.ValidateRange((long)n, (long)byte.MinValue, 5L));\n",
        ),
        (
            "big",
            "n",
            "writer.WriteU64(writer.ValidateRange((ulong)n, 1ul, 9ul));\n",
        ),
        ("child", "child", "ChildCodec.Write(writer, child);\n"),
        ("kind", "kind", "KindCodec.Write(writer, kind);\n"),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        assert_eq!(
            Support::render_write_value(&builder, &shape, value),
            expected,
            "{field}"
        );
    }
}

#[test]
fn should_write_nullable_value_and_reference_types_through_codec_presence_writes() {
    let schema = SchemaFixture::parse("struct S { n: u32?, s: string? }");
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    let n_shape = SchemaFixture::field_shape(&schema, "S", "n");
    let s_shape = SchemaFixture::field_shape(&schema, "S", "s");

    let n_text = Support::render_write_value(&builder, &n_shape, "n_opt");

    assert_eq!(
        n_text,
        "var value0 = n_opt;\nif (value0 == null)\n{\n    writer.WritePresenceFlag(0);\n}\nelse\n{\n    writer.WritePresenceFlag(1);\n    writer.WriteU32(value0.Value);\n}\n"
    );

    let s_text = Support::render_write_value(&builder, &s_shape, "s_opt");

    assert_eq!(
        s_text,
        "var value1 = s_opt;\nif (value1 == null)\n{\n    writer.WritePresenceFlag(0);\n}\nelse\n{\n    writer.WritePresenceFlag(1);\n    writer.WriteString(value1);\n}\n"
    );

    builder.reset_locals();
    assert!(
        Support::render_write_value(&builder, &s_shape, "s_opt").starts_with("var value0 = s_opt;")
    );
}

#[test]
fn should_write_lists_and_records_with_length_validation_and_item_validation_loops() {
    let schema = SchemaFixture::parse(
        "struct S { plain: list<u32>, items: list<string(1..=4)>(1..=5), map: record<string, u32>, rich_map: record<string, string(1..)> }",
    );
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    let plain = Support::render_write_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "plain"),
        "values",
    );

    assert_eq!(
        plain,
        "var items0 = values;\nwriter.WriteLength(items0.Count);\nforeach (var item1 in items0)\n{\n    writer.WriteU32(item1);\n}\n"
    );

    let items = Support::render_write_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "items"),
        "values",
    );

    assert_eq!(
        items,
        "var items2 = values;\nwriter.WriteValidatedLength(items2.Count, 1L, 5L);\nwriter.Enter(-1);\nforeach (var item3 in items2)\n{\n    writer.Advance();\n    writer.WriteValidatedString(item3, 1L, 4L, null);\n}\nwriter.Exit();\n"
    );

    let map = Support::render_write_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "map"),
        "map",
    );

    assert_eq!(
        map,
        "var record4 = map;\nwriter.WriteLength(record4.Count);\nforeach (var entry5 in record4)\n{\n    writer.WriteString(entry5.Key);\n    writer.WriteU32(entry5.Value);\n}\n"
    );

    builder.reset_locals();

    let rich_map = Support::render_write_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "rich_map"),
        "map",
    );

    assert_eq!(
        rich_map,
        "var record0 = map;\nwriter.WriteLength(record0.Count);\nwriter.Enter(-1);\nforeach (var entry1 in record0)\n{\n    writer.Advance();\n    writer.WriteString(entry1.Key);\n    writer.WriteValidatedString(entry1.Value, 1L, long.MaxValue, null);\n}\nwriter.Exit();\n"
    );
}

#[test]
fn should_read_expressions_for_scalars_bounds_declared_nullable_and_containers() {
    let schema = SchemaFixture::parse(
        "struct Child { v: u32 }\nenum Kind { A, B }\nstruct S { b: bool, c: char, s: string, u: string<utf16le>, vs: string(1..=4), by: bytes, vb: bytes(2..=8), n: u32, small: u8(..=5), big: u64(1..=9), child: Child, kind: Kind, un: u32?, ns: string?, list: list<u32>, map: record<string, u32>, nl: list<u32>? }",
    );
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    for (field, expected) in [
        ("b", Some("reader.ReadBool()".to_owned())),
        ("c", Some("reader.ReadChar()".to_owned())),
        ("s", Some("reader.ReadString()".to_owned())),
        ("u", Some("reader.ReadUtf16Le()".to_owned())),
        (
            "vs",
            Some("reader.ReadValidatedString(1L, 4L, null)".to_owned()),
        ),
        ("by", Some("reader.ReadBytes()".to_owned())),
        ("vb", Some("reader.ReadValidatedBytes(2L, 8L)".to_owned())),
        ("n", Some("reader.ReadU32()".to_owned())),
        (
            "small",
            Some(
                "(byte)reader.ValidateRange((long)reader.ReadU8(), (long)byte.MinValue, 5L)"
                    .to_owned(),
            ),
        ),
        (
            "big",
            Some("reader.ValidateRange((ulong)reader.ReadU64(), 1ul, 9ul)".to_owned()),
        ),
        ("child", Some("ChildCodec.Read(reader)".to_owned())),
        ("kind", Some("KindCodec.Read(reader)".to_owned())),
        (
            "un",
            Some("reader.ReadBool() ? (uint?)reader.ReadU32() : null".to_owned()),
        ),
        (
            "ns",
            Some("reader.ReadBool() ? (string?)reader.ReadString() : null".to_owned()),
        ),
        ("list", None),
        ("map", None),
        ("nl", None),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);

        assert_eq!(builder.read_expression(&shape), expected, "{field}");
    }
}

#[test]
fn should_read_container_values_and_nullable_containers() {
    let schema = SchemaFixture::parse(
        "struct S { list: list<u32>, constrained: list<string(1..=4)>, map: record<string, u32>, nl: list<u32>? }",
    );
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    let list = Support::render_read_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "list"),
        "items",
    );

    assert_eq!(
        list,
        "var items = new global::System.Collections.Generic.List<uint>();\nvar count0 = reader.ReadLength();\nfor (var index1 = 0; index1 < count0; index1++)\n{\n    items.Add(reader.ReadU32());\n}\n"
    );

    builder.reset_locals();

    let constrained = Support::render_read_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "constrained"),
        "names",
    );

    assert_eq!(
        constrained,
        "var names = new global::System.Collections.Generic.List<string>();\nvar count0 = reader.ReadLength();\nreader.Enter(-1);\nfor (var index1 = 0; index1 < count0; index1++)\n{\n    reader.Advance();\n    names.Add(reader.ReadValidatedString(1L, 4L, null));\n}\nreader.Exit();\n"
    );

    builder.reset_locals();

    let map = Support::render_read_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "map"),
        "map",
    );

    assert_eq!(
        map,
        "var map = new global::System.Collections.Generic.Dictionary<string, uint>();\nvar count0 = reader.ReadLength();\nfor (var index1 = 0; index1 < count0; index1++)\n{\n    var key2 = reader.ReadString();\n    var item3 = reader.ReadU32();\n    map[key2] = item3;\n}\n"
    );

    builder.reset_locals();

    let nl = Support::render_read_value(
        &builder,
        &SchemaFixture::field_shape(&schema, "S", "nl"),
        "opt",
    );

    assert!(nl.starts_with("global::System.Collections.Generic.IReadOnlyList<uint>? opt = null;\nif (reader.ReadBool())\n{\n"), "{nl}");
    assert!(nl.ends_with("    opt = value0;\n}\n"), "{nl}");
}

#[test]
fn should_write_and_read_fields_with_flag_terms_enter_exit_and_property_forms() {
    let schema = SchemaFixture::parse(
        "struct S { flag: bool, opt_str?: string, req: string(1..=3), opt_num?: u32, both?: u32? }",
    );
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let fields = Support::struct_fields(&layout, "S");
    let owner = builder.create_owner("S".to_owned(), fields);

    let both_plan = fields
        .fields()
        .find(|field| field.field.name == "both")
        .expect("both is planned");
    let both_property = Property::new(&schema, both_plan, &owner);

    assert_eq!(both_plan.position, 4);
    assert_eq!(both_plan.presence.present, Some(Bit { unit: 0, mask: 8 }));
    assert_eq!(both_plan.presence.non_null, Some(Bit { unit: 0, mask: 16 }));
    assert!(matches!(both_plan.value, FieldValue::Value(_)));
    assert_eq!(both_property.cs.form(), PropertyForm::OptionalNullable);
    assert_eq!(fields.blocks[0].flags, [31]);

    let mut write_code = CsCode::default();

    builder.write_fields(&mut write_code, fields, &owner, "body");

    assert_eq!(
        write_code.into_text(),
        concat!(
            "writer.WriteFlagsRaw((body.Flag ? 1 : 0) | (body.OptStr != null ? 2 : 0) | (body.OptNum != null ? 4 : 0) | (body.Both.HasValue ? 8 : 0) | ((body.Both.HasValue && body.Both.Value != null) ? 16 : 0));\n",
            "if (body.OptStr != null)\n{\n",
            "    writer.WriteString(body.OptStr!);\n",
            "}\n",
            "writer.Enter(2);\n",
            "writer.WriteValidatedString(body.Req, 1L, 3L, null);\n",
            "writer.Exit();\n",
            "if (body.OptNum != null)\n{\n",
            "    writer.WriteU32(body.OptNum.Value);\n",
            "}\n",
            "if (body.Both.HasValue && body.Both.Value != null)\n{\n",
            "    writer.WriteU32(body.Both.Value.Value);\n",
            "}\n",
        )
    );

    let mut read_code = CsCode::default();
    let locals = builder.read_fields(&mut read_code, fields, &owner);

    assert_eq!(
        locals,
        [
            "fieldFlag",
            "fieldOptStr",
            "fieldReq",
            "fieldOptNum",
            "fieldBoth"
        ]
    );
    assert_eq!(
        read_code.into_text(),
        concat!(
            "var flags0 = reader.ReadFlags(31);\n",
            "bool fieldFlag = (flags0 & 1) != 0;\n",
            "string? fieldOptStr = null;\n",
            "if ((flags0 & 2) != 0)\n{\n",
            "    var value1 = reader.ReadString();\n",
            "    fieldOptStr = value1;\n",
            "}\n",
            "reader.Enter(2);\n",
            "string fieldReq = reader.ReadValidatedString(1L, 3L, null);\n",
            "reader.Exit();\n",
            "uint? fieldOptNum = null;\n",
            "if ((flags0 & 4) != 0)\n{\n",
            "    var value2 = reader.ReadU32();\n",
            "    fieldOptNum = value2;\n",
            "}\n",
            "global::Typeport.Typedef.Core.Values.Optional<uint?> fieldBoth = default;\n",
            "if ((flags0 & 8) != 0)\n{\n",
            "    if ((flags0 & 16) != 0)\n",
            "    {\n",
            "        var value3 = reader.ReadU32();\n",
            "        fieldBoth = new global::Typeport.Typedef.Core.Values.Optional<uint?>(value3);\n",
            "    }\n",
            "    else\n",
            "    {\n",
            "        fieldBoth = new global::Typeport.Typedef.Core.Values.Optional<uint?>(null);\n",
            "    }\n",
            "}\n",
        )
    );
}

#[test]
fn should_emit_local_validation_positions_for_external_subset_fields() {
    let schema =
        SchemaFixture::parse("struct S { first: u32, b: string(1..=3), c: string(2..=6) }");
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let b = SchemaFixture::field(&schema, "S", "b");
    let c = SchemaFixture::field(&schema, "S", "c");
    let subset = layout.plan_fields(&[c, b]);
    let owner = builder.create_owner("External".to_owned(), &subset);

    let mut write_code = CsCode::default();

    builder.write_fields(&mut write_code, &subset, &owner, "body");

    assert_eq!(
        write_code.into_text(),
        concat!(
            "writer.Enter(0);\n",
            "writer.WriteValidatedString(body.B, 1L, 3L, null);\n",
            "writer.Exit();\n",
            "writer.Enter(1);\n",
            "writer.WriteValidatedString(body.C, 2L, 6L, null);\n",
            "writer.Exit();\n",
        )
    );

    builder.reset_locals();

    let mut read_code = CsCode::default();
    let locals = builder.read_fields(&mut read_code, &subset, &owner);

    assert_eq!(locals, ["fieldB", "fieldC"]);
    assert_eq!(
        read_code.into_text(),
        concat!(
            "reader.Enter(0);\n",
            "string fieldB = reader.ReadValidatedString(1L, 3L, null);\n",
            "reader.Exit();\n",
            "reader.Enter(1);\n",
            "string fieldC = reader.ReadValidatedString(2L, 6L, null);\n",
            "reader.Exit();\n",
        )
    );
}

#[test]
fn should_wrap_cross_minor_imported_fields_in_enter_import_minor_scopes() {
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
                    "use level 1.0;\nstruct S { limit: Limit, local: u8 }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0;\nstruct S { limit: Limit, local: u8 }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1;\nstruct S { limit: Limit, local: u8 }",
                ),
            ],
        )
        .expect("the importer versions build");
    let version = versions.latest().expect("latest");
    let layout = BinaryLayout::new(&version.definition, &version.additions);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let ty = SchemaFixture::field_type(&version.definition, "S", "limit");

    let mut code = CsCode::default();

    builder.write_at_import_minor(&mut code, "writer", &ty, |code| {
        code.write_line("writer.WriteLimit(value);");
    });
    assert_eq!(
        code.into_text(),
        "var importerMinor0 = writer.EnterImportMinor(0, 0, 1);\nwriter.WriteLimit(value);\nwriter.Minor = importerMinor0;\n"
    );

    let mut second = CsCode::default();

    builder.write_at_import_minor(&mut second, "reader", &ty, |code| {
        code.write_line("var v = reader.ReadLimit();");
    });
    assert_eq!(
        second.into_text(),
        "var importerMinor1 = reader.EnterImportMinor(0, 0, 1);\nvar v = reader.ReadLimit();\nreader.Minor = importerMinor1;\n"
    );

    let local_ty = SchemaFixture::field_type(&version.definition, "S", "local");
    let mut local_code = CsCode::default();

    builder.write_at_import_minor(&mut local_code, "writer", &local_ty, |code| {
        code.write_line("writer.Direct();");
    });
    assert_eq!(local_code.into_text(), "writer.Direct();\n");

    builder.reset_locals();

    let mut reset_code = CsCode::default();

    builder.write_at_import_minor(&mut reset_code, "writer", &ty, |code| {
        code.write_line("writer.Direct();");
    });
    assert_eq!(
        reset_code.into_text(),
        "var importerMinor0 = writer.EnterImportMinor(0, 0, 1);\nwriter.Direct();\nwriter.Minor = importerMinor0;\n"
    );
}

#[test]
fn should_declare_later_minor_absent_defaults_before_reading_minor_blocks() {
    let versions = VersionHistory::<Schema>::from_sources(
        "read-blocks",
        &[
            (Version::new(1, 0), "struct S { a: u32 }"),
            (
                Version::new(1, 1),
                "struct S { a: u32, label: string = \"x\" }",
            ),
        ],
    )
    .expect("the versions build");
    let latest = versions.latest().expect("latest");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let fields = Support::struct_fields(&layout, "S");
    let owner: CsOwner = builder.create_owner("S".to_owned(), fields);

    let mut code = CsCode::default();
    let locals = builder.read_fields(&mut code, fields, &owner);
    let text = code.into_text();

    assert_eq!(locals, ["fieldA", "fieldLabel"]);
    assert!(text.contains("string fieldLabel = \"x\";"), "{text}");
    assert!(text.contains("if (reader.Minor >= 1)\n{"), "{text}");
    assert!(
        text.contains("    fieldLabel = reader.ReadString();"),
        "{text}"
    );

    let field_plan = &fields.blocks[0].fields[0];
    let property = Property::new(&latest.definition, field_plan, &owner);

    assert_eq!(property.plan.field.name, "a");
    assert_eq!(property.cs.name, "A");
    assert_eq!(property.cs.form(), typedef_cs::PropertyForm::Mandatory);
}

#[test]
fn should_expose_the_layout_and_codec_by_reference() {
    let schema = SchemaFixture::parse("struct S { s: string(1..=4) }");
    let layout = BinaryLayout::new(&schema, &crate::support::ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);

    assert!(std::ptr::eq(builder.layout(), std::ptr::from_ref(&layout)));
    assert!(std::ptr::eq(
        builder.codec(),
        std::ptr::from_ref(&ByteCodec as &dyn BinaryLayoutCodec)
    ));
}
