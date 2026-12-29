use typecast_binary_layout::BinaryLayout;
use typecast_binary_layout_cs::{BinaryCodec, BinaryStatementBuilder};
use typedef_cs::{CsCode, CsCodec};
use typedef_schema::{Schema, TypeKind, Version, VersionHistory};
use typedef_test_support::SchemaFixture;

use crate::support::{ADDITIONS, ByteCodec};

#[test]
fn should_write_struct_members_with_value_and_reader_writer_parameters() {
    let schema = SchemaFixture::parse("struct Point { x: u32, user_name: string }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let declaration = schema.find_declaration("Point").expect("Point");

    let mut code = CsCode::default();

    codec.write_struct_members(&mut code, declaration);

    let expected = concat!(
        "\npublic static void Write(global::TestCompany.Codec.BinaryWriter writer, Point value)\n{\n",
        "    writer.WriteU32(value.X);\n",
        "    writer.WriteString(value.UserName);\n",
        "}\n",
        "\npublic static Point Read(global::TestCompany.Codec.BinaryReader reader)\n{\n",
        "    uint fieldX = reader.ReadU32();\n",
        "    string fieldUserName = reader.ReadString();\n",
        "    return new Point(fieldX, fieldUserName);\n",
        "}\n",
    );

    assert_eq!(code.into_text(), expected);
}

#[test]
fn should_write_union_members_with_switch_dispatch_and_error_path_exceptions() {
    let schema = SchemaFixture::parse("union U { Empty, Num(u32), Pair { x: u32, flag: bool } }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let declaration = schema.find_declaration("U").expect("U");

    let mut code = CsCode::default();

    codec.write_union_members(&mut code, declaration);

    let text = code.into_text();

    assert!(
        text.contains("case U.Empty variant: EmptyCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("case U.Num variant: NumCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("case U.Pair variant: PairCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("default: throw new global::System.ArgumentNullException(nameof(value));"),
        "{text}"
    );
    assert!(
        text.contains("case 0: return EmptyCodec.Read(reader);"),
        "{text}"
    );
    assert!(
        text.contains("case 1: return NumCodec.Read(reader);"),
        "{text}"
    );
    assert!(
        text.contains("case 2: return PairCodec.Read(reader);"),
        "{text}"
    );
    assert!(text.contains("default: throw new global::TestCompany.Codec.Errors.DecodeException($\"no variant {index} of `U`\");"), "{text}");
}

#[test]
fn should_write_variant_members_for_unit_value_and_fields_payloads() {
    let schema = SchemaFixture::parse("union U { Empty, Num(u32), Pair { x: u32, flag: bool } }");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let union = schema.find_declaration("U").expect("U");
    let TypeKind::Union(variants) = &union.kind else {
        panic!("a union");
    };

    let mut unit_code = CsCode::default();

    codec.write_variant_members(&mut unit_code, union, &variants[0]);

    assert_eq!(
        unit_code.into_text(),
        concat!(
            "\npublic static void Write(global::TestCompany.Codec.BinaryWriter writer, U.Empty value)\n{\n",
            "    writer.WriteU8((byte)(0u));\n",
            "}\n",
            "\npublic static U.Empty Read(global::TestCompany.Codec.BinaryReader reader)\n{\n",
            "    return new U.Empty();\n",
            "}\n",
        )
    );

    let mut value_code = CsCode::default();

    codec.write_variant_members(&mut value_code, union, &variants[1]);

    assert_eq!(
        value_code.into_text(),
        concat!(
            "\npublic static void Write(global::TestCompany.Codec.BinaryWriter writer, U.Num value)\n{\n",
            "    writer.WriteU8((byte)(1u));\n",
            "    writer.WriteU32(value.Value);\n",
            "}\n",
            "\npublic static U.Num Read(global::TestCompany.Codec.BinaryReader reader)\n{\n",
            "    var value = reader.ReadU32();\n",
            "    return new U.Num(value);\n",
            "}\n",
        )
    );

    let mut fields_code = CsCode::default();

    codec.write_variant_members(&mut fields_code, union, &variants[2]);

    assert_eq!(
        fields_code.into_text(),
        concat!(
            "\npublic static void Write(global::TestCompany.Codec.BinaryWriter writer, U.Pair value)\n{\n",
            "    writer.WriteU8((byte)(2u));\n",
            "    writer.WriteFlagsRaw((value.Flag ? 1 : 0));\n",
            "    writer.WriteU32(value.X);\n",
            "}\n",
            "\npublic static U.Pair Read(global::TestCompany.Codec.BinaryReader reader)\n{\n",
            "    var flags0 = reader.ReadFlags(1);\n",
            "    bool fieldFlag = (flags0 & 1) != 0;\n",
            "    uint fieldX = reader.ReadU32();\n",
            "    return new U.Pair(fieldX, fieldFlag);\n",
            "}\n",
        )
    );
}

#[test]
fn should_write_enumeration_members_with_only_later_minor_guards_and_grouped_cases() {
    let versions = VersionHistory::<Schema>::from_sources(
        "enum-members",
        &[
            (Version::new(1, 0), "enum E { A = 3, B = 7 }"),
            (Version::new(1, 1), "enum E { A = 3, B = 7, C = 9 }"),
        ],
    )
    .expect("the versions build");
    let latest = versions.latest().expect("latest");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let builder = BinaryStatementBuilder::new(&ByteCodec, &layout);
    let codec = BinaryCodec::new(&builder);
    let declaration = latest.definition.find_declaration("E").expect("E");

    let mut code = CsCode::default();

    codec.write_enumeration_members(&mut code, declaration);

    let text = code.into_text();

    assert!(
        text.contains("if (value == E.C && writer.Minor < 1)"),
        "{text}"
    );
    assert!(!text.contains("value == E.A &&"), "{text}");
    assert!(!text.contains("value == E.B &&"), "{text}");
    assert!(text.contains("throw new global::TestCompany.Codec.Errors.EncodeException(global::TestCompany.Codec.Errors.EncodeFailure.Unavailable);"), "{text}");
    assert!(text.contains("writer.WriteU8((byte)(ordinal));"), "{text}");
    assert!(text.contains("case 0u: return E.A;"), "{text}");
    assert!(text.contains("case 1u: return E.B;"), "{text}");
    assert!(text.contains("case 2u: return E.C;"), "{text}");
    assert!(text.contains("default: throw new global::TestCompany.Codec.Errors.DecodeException($\"no member {ordinal} of `E`\");"), "{text}");
}
