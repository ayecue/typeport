use typedef_schema::{AdditionTable, MigrationSurvey, Schema};
use typedef_test_support::SchemaFixture;

use crate::support::Support;

#[test]
fn should_generate_struct_read_write_for_scalars_lists_nullable_and_declared_types() {
    let schema = SchemaFixture::parse(
        "enum Mode { A, B }\nstruct Child { v: u32 }\nunion Wire { None, Value { x: u32 } }\nstruct Sample { flag: bool, small: i16, big: u64, real: f64, text: string, wide: string<utf16le>, mode: Mode, child: Child, wire: Wire, flags: list<bool>, maybe: u32?, label: string? }",
    );
    let text = Support::struct_members(&schema, &AdditionTable::EMPTY, "Sample");

    assert!(
        text.contains("public static void Write(global::Typeport.Typecast.Termbase.Write.TermbaseWriter writer, Sample value)"),
        "{text}"
    );
    assert!(
        text.contains("public static Sample Read(global::Typeport.Typecast.Termbase.Read.TermbaseReader reader)"),
        "{text}"
    );

    for snippet in [
        "writer.WriteBool(value.Flag);",
        "writer.WriteI16(value.Small);",
        "writer.WriteU64(value.Big);",
        "writer.WriteF64(value.Real);",
        "writer.WriteString(value.Text);",
        "writer.WriteString(value.Wide);",
        "ModeCodec.Write(writer, value.Mode);",
        "ChildCodec.Write(writer, value.Child);",
        "WireCodec.Write(writer, value.Wire);",
        "writer.WriteLength(items0.Count);",
        "foreach (var item1 in items0)",
        "writer.WriteBool(true);",
        "writer.WriteBool(false);",
        "return new Sample(fieldFlag, fieldSmall, fieldBig, fieldReal, fieldText, fieldWide, fieldMode, fieldChild, fieldWire, fieldFlags, fieldMaybe, fieldLabel);",
        "reader.EnterField(\"flag\");",
        "reader.EnterField(\"label\");",
        "reader.Exit();",
        "ModeCodec.Read(reader)",
        "ChildCodec.Read(reader)",
        "WireCodec.Read(reader)",
        "reader.ReadString()",
        "items0.Add(reader.ReadBool());",
        "global::System.Math.Min(count1, reader.UnreadValues)",
    ] {
        assert!(text.contains(snippet), "missing {snippet:?} in {text}");
    }
}

#[test]
fn should_write_unit_lists_with_write_units_and_read_typed_unit_methods() {
    for (element, method) in [
        ("u8", "ReadUnitsU8"),
        ("u16", "ReadUnitsU16"),
        ("u32", "ReadUnitsU32"),
    ] {
        let schema = SchemaFixture::parse(&format!(
            "const tag unit_list on field;\nstruct S {{ @unit_list data: list<{element}> }}"
        ));
        let text = Support::struct_members(&schema, &AdditionTable::EMPTY, "S");

        assert!(
            text.contains("writer.WriteUnits(value.Data);"),
            "{element}: {text}"
        );
        assert!(
            text.contains(&format!("reader.{method}()")),
            "{element}: {text}"
        );
        assert!(!text.contains("WriteLength"), "{text}");
    }
}

#[test]
fn should_wrap_later_minor_fields_and_apply_default_constant_copy_and_map_fills() {
    let mut schema = SchemaFixture::parse(
        "enum Mode { Low, High }\nstruct Sample { base: u32, flag: bool, mode: Mode, defaulted: u32 = 42, constant_filled: u32, copy_filled: u32, bool_mapped: u32, switch_mapped: u32 }",
    );
    let mut additions = AdditionTable::default();

    let fields = [
        ("defaulted", "Defaulted", None, "42u"),
        (
            "constant_filled",
            "ConstantFilled",
            Some("constant 7"),
            "7u",
        ),
        ("copy_filled", "CopyFilled", Some("copy base"), "fieldBase"),
        (
            "bool_mapped",
            "BoolMapped",
            Some("map flag true=100,false=200"),
            "(uint)(fieldFlag ? 100u : 200u)",
        ),
        (
            "switch_mapped",
            "SwitchMapped",
            Some("map mode Low=10,High=20"),
            r#"fieldMode switch { Mode.Low => 10u, Mode.High => 20u, _ => throw new global::System.InvalidOperationException("the fill map is not exhaustive") }"#,
        ),
    ];

    for (name, _, response, _) in fields {
        if let Some(response) = response {
            let fill = MigrationSurvey::<Schema>::parse_fill(response).expect("a fill");

            SchemaFixture::set_fill(&mut schema, "Sample", name, fill);
        }

        additions.set_field(SchemaFixture::field(&schema, "Sample", name).id, 1);
    }

    let text = Support::struct_members(&schema, &additions, "Sample");

    assert_eq!(
        text.matches("if (writer.Minor").count(),
        fields.len(),
        "{text}"
    );
    assert_eq!(
        text.matches("if (reader.Minor").count(),
        fields.len(),
        "{text}"
    );
    for (name, property, _, fallback) in fields {
        let write = format!(
            "if (writer.Minor >= 1)\n    {{\n        writer.WriteU32(value.{property});\n    }}"
        );
        let read = format!(
            r#"if (reader.Minor >= 1)
    {{
        reader.EnterField("{name}");
        field{property} = reader.ReadU32();
        reader.Exit();
    }}
    else
    {{
        field{property} = {fallback};
    }}"#
        );

        assert!(text.contains(&write), "missing {write} in {text}");
        assert!(text.contains(&read), "missing {read} in {text}");
    }

    assert!(text.contains("return new Sample(fieldBase, fieldFlag, fieldMode, fieldDefaulted, fieldConstantFilled, fieldCopyFilled, fieldBoolMapped, fieldSwitchMapped);"), "{text}");
}

#[test]
fn should_reset_local_numbering_between_write_and_read_methods() {
    let schema = SchemaFixture::parse("struct Sample { a: list<u32>, b: u32?, c: u32? }");
    let text = Support::struct_members(&schema, &AdditionTable::EMPTY, "Sample");

    let (write, read) = text
        .split_once("public static Sample Read")
        .expect("read method");

    for declaration in [
        "var items0 = value.A;",
        "foreach (var item1 in items0)",
        "if (value.B is uint value2)",
        "if (value.C is uint value3)",
    ] {
        assert!(
            write.contains(declaration),
            "missing {declaration} in {write}"
        );
    }

    for declaration in [
        "var count1 = reader.ReadLength();",
        "var items0 = new global::System.Collections.Generic.List<uint>(global::System.Math.Min(count1, reader.UnreadValues));",
        "for (var index2 = 0; index2 < count1; index2++)",
        "uint? value3 = null;",
        "uint? fieldB = value3;",
        "uint? value4 = null;",
        "uint? fieldC = value4;",
    ] {
        assert!(
            read.contains(declaration),
            "missing {declaration} in {read}"
        );
    }
}

#[test]
fn should_generate_union_switch_dispatch_and_variant_error_wrapping() {
    let schema = SchemaFixture::parse("union Shape { Dot, Rect { width: u32, height: u32 } }");
    let text = Support::union_members(&schema, &AdditionTable::EMPTY, "Shape");

    assert!(text.contains("switch (value)"), "{text}");
    assert!(
        text.contains("case Shape.Dot variant: DotCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("case Shape.Rect variant: RectCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("default: throw new global::System.ArgumentNullException(nameof(value));"),
        "{text}"
    );
    assert!(text.contains("var index = reader.ReadU32();"), "{text}");
    assert!(
        text.contains("case 0: return DotCodec.Read(reader);"),
        "{text}"
    );
    assert!(
        text.contains("case 1: return RectCodec.Read(reader);"),
        "{text}"
    );
    assert!(text.contains("default: throw new global::Typeport.Typecast.Binary.Errors.DecodeException($\"no variant {index} of `Shape`\");"), "{text}");
    assert!(
        text.contains("catch (global::Typeport.Typecast.Termbase.FieldException error)"),
        "{text}"
    );
    assert!(text.contains("throw error.WithVariant(index);"), "{text}");
}

#[test]
fn should_guard_later_minor_variants_and_write_variant_index_before_fields() {
    let schema = SchemaFixture::parse("union U { None, Added { v: u32 } }");
    let mut additions = AdditionTable::default();

    additions.set_variant(SchemaFixture::variant_id(&schema, "U", "Added"), 2);

    let none_text = Support::variant_members(&schema, &additions, "U", "None");

    assert!(none_text.contains("writer.WriteU32(0);"), "{none_text}");
    assert!(!none_text.contains("writer.Minor <"), "{none_text}");
    assert!(none_text.contains("return new U.None();"), "{none_text}");

    let added_text = Support::variant_members(&schema, &additions, "U", "Added");

    assert!(
        added_text.contains(
            r#"if (writer.Minor < 2)
    {
        throw writer.CreateUnavailableException("U.Added", 2);
    }
    writer.WriteU32(1);
    writer.WriteU32(value.V);"#
        ),
        "{added_text}"
    );
    assert!(
        added_text.contains("return new U.Added(fieldV);"),
        "{added_text}"
    );
}

#[test]
fn should_guard_later_minor_enumeration_members_and_group_sparse_values() {
    let schema = SchemaFixture::parse("enum Code { First = 3, Second = 9, Third = 12 }");
    let mut additions = AdditionTable::default();

    additions.set_member(SchemaFixture::member_id(&schema, "Code", "Third"), 4);

    let text = Support::enumeration_members(&schema, &additions, "Code");

    assert_eq!(text.matches("writer.Minor").count(), 1, "{text}");
    assert!(
        text.contains(
            r#"if (value == Code.Third && writer.Minor < 4)
    {
        throw writer.CreateUnavailableException("Code.Third", 4);
    }
    writer.WriteU32((uint)value);"#
        ),
        "{text}"
    );
    assert!(
        text.contains("case 3: case 9: case 12: return (Code)value;"),
        "{text}"
    );
    assert!(
        text.contains(
            "default: throw reader.CreateException($\"is {value}, not a member of `Code`\");"
        ),
        "{text}"
    );
}
