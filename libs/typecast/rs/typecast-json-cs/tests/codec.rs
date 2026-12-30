use std::path::Path;

use typecast_json_cs::{JSON_READER_PARAMETER, JSON_WRITER_PARAMETER};
use typedef_schema::{AdditionTable, Schema, Version, VersionHistory};
use typedef_test_support::{SchemaFixture, TempRoot};

use crate::support::Support;

#[test]
fn should_expose_global_reader_and_writer_parameter_constants() {
    assert_eq!(
        JSON_WRITER_PARAMETER,
        "global::Typeport.Typecast.Json.Write.JsonWriter writer"
    );
    assert_eq!(
        JSON_READER_PARAMETER,
        "global::Typeport.Typecast.Json.Read.JsonReader reader"
    );
}

#[test]
fn should_write_struct_entries_for_all_four_property_forms_with_matching_codec_shapes() {
    let schema = SchemaFixture::parse(
        "struct Sample { req: u32, opt_n?: u32, opt_s?: string, nul: string?, both?: string? }",
    );
    let text = Support::struct_text(&schema, &AdditionTable::EMPTY, "Sample");

    assert!(
        text.contains("writer.WriteKey(\"req\");\n    JsonReqCodec.Write(writer, value.Req);"),
        "{text}"
    );
    assert!(text.contains("if (value.OptN != null)"), "{text}");
    assert!(
        text.contains("JsonOptNCodec.Write(writer, value.OptN.Value);"),
        "{text}"
    );
    assert!(text.contains("if (value.OptS != null)"), "{text}");
    assert!(
        text.contains("JsonOptSCodec.Write(writer, value.OptS);"),
        "{text}"
    );
    assert!(
        text.contains("writer.WriteKey(\"nul\");\n    JsonNulCodec.Write(writer, value.Nul);"),
        "{text}"
    );
    assert!(text.contains("if (value.Both.HasValue)"), "{text}");
    assert!(
        text.contains("JsonBothCodec.Write(writer, value.Both.Value);"),
        "{text}"
    );

    assert!(text.contains("IJsonCodec<uint> JsonOptNCodec"), "{text}");
    assert!(text.contains("IJsonCodec<string?> JsonNulCodec"), "{text}");
    assert!(text.contains("IJsonCodec<string?> JsonBothCodec"), "{text}");
    assert!(
        text.contains(
            "new global::Typeport.Typedef.Core.Values.Optional<string?>(JsonBothCodec.Read(reader))"
        ),
        "{text}"
    );
}

#[test]
fn should_emit_custom_json_keys_previous_key_cases_unknown_handling_and_omittable_arguments() {
    let mut schema = SchemaFixture::parse(
        "struct Sample { my_field: u32, req: string, opt?: u32, defaulted: u32 = 5 }",
    );

    SchemaFixture::field_mut(&mut schema, "Sample", "my_field").previous_name =
        Some("old_key".to_owned());

    let json_name_schema = SchemaFixture::parse(
        "tag json_name: string on field;\nstruct Renamed { @json_name(\"$id\") field_id: u32 }",
    );

    let text = Support::struct_text(&schema, &AdditionTable::EMPTY, "Sample");

    assert!(
        text.contains("case \"myField\": case \"oldKey\":"),
        "{text}"
    );
    assert!(text.contains("writer.WriteKey(\"myField\");"), "{text}");
    assert!(
        text.contains(
            r#"default:
            {
                if (reader.RejectsUnknownFields)
                {
                    throw reader.FailUnknownField(key, "Sample");
                }
                reader.Skip();
                break;
            }"#
        ),
        "{text}"
    );
    assert!(
        text.contains(
            r#"if (!hasfieldReq)
    {
        throw reader.FailMissingField(scope.Offset, "req");
    }"#
        ),
        "{text}"
    );
    assert!(!text.contains("if (!hasfieldOpt)"), "{text}");
    assert!(!text.contains("if (!hasfieldDefaulted)"), "{text}");
    assert!(
        text.contains("return new Sample(fieldMyField, fieldReq, hasfieldOpt ? fieldOpt : null, hasfieldDefaulted ? fieldDefaulted : 5u);"),
        "{text}"
    );

    let renamed_text = Support::struct_text(&json_name_schema, &AdditionTable::EMPTY, "Renamed");

    assert!(
        renamed_text.contains("writer.WriteKey(\"$id\");"),
        "{renamed_text}"
    );
    assert!(renamed_text.contains("case \"$id\":"), "{renamed_text}");
}

#[test]
fn should_preserve_narrow_integer_types_in_json_defaults() {
    for (number, keyword, min, max) in [
        ("u8", "byte", 0, 255),
        ("i8", "sbyte", -128, 127),
        ("u16", "ushort", 0, 65535),
        ("i16", "short", -32768, 32767),
    ] {
        for value in [min, max] {
            let schema =
                SchemaFixture::parse(&format!("struct Sample {{ count: {number} = {value} }}"));
            let text = Support::struct_text(&schema, &AdditionTable::EMPTY, "Sample");

            assert!(
                text.contains(&format!(
                    "hasfieldCount ? fieldCount : ({keyword})({value})"
                )),
                "{text}"
            );
        }
    }
}

#[test]
fn should_write_fill_assignments_with_source_presence_checks_for_copy_and_map_only() {
    let history = VersionHistory::<Schema>::load(
        &Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures/fill"),
    )
    .expect("the fill fixture loads");
    let version = history.latest().expect("a version");
    let text = Support::struct_text(&version.definition, &version.additions, "Task");

    for block in [
        r#"if (!hasfieldOwner)
    {
        if (!hasfieldClient)
        {
            throw reader.FailMissingField(scope.Offset, "client");
        }
        fieldOwner = fieldClient;
        hasfieldOwner = true;
    }"#,
        r#"if (!hasfieldPriority)
    {
        if (!hasfieldLevel)
        {
            throw reader.FailMissingField(scope.Offset, "level");
        }
        fieldPriority = fieldLevel switch { Level.Low => (byte)(1), Level.High => (byte)(2), _ => throw new global::System.InvalidOperationException("the fill map is not exhaustive") };
        hasfieldPriority = true;
    }"#,
        r"if (!hasfieldRetries)
    {
        fieldRetries = (byte)(3);
        hasfieldRetries = true;
    }",
        r#"if (!hasfieldEffort)
    {
        if (!hasfieldIsUrgent)
        {
            throw reader.FailMissingField(scope.Offset, "isUrgent");
        }
        fieldEffort = fieldIsUrgent switch { true => (byte)(8), false => (byte)(5) };
        hasfieldEffort = true;
    }"#,
    ] {
        assert!(text.contains(block), "missing {block} in {text}");
    }
}

#[test]
fn should_guard_later_minor_fields_only_when_writing() {
    let schema = SchemaFixture::parse("struct Sample { base: u32, later: u32 = 1 }");
    let mut additions = AdditionTable::default();

    additions.set_field(SchemaFixture::field(&schema, "Sample", "later").id, 2);

    let text = Support::struct_text(&schema, &additions, "Sample");

    assert!(
        text.contains(
            r#"if (writer.Minor >= 2)
    {
        writer.WriteKey("later");
        JsonLaterCodec.Write(writer, value.Later);
    }"#
        ),
        "{text}"
    );
    assert!(
        text.contains("return new Sample(fieldBase, hasfieldLater ? fieldLater : 1u);"),
        "{text}"
    );
    assert!(!text.contains("reader.Minor"), "{text}");
}

#[test]
fn should_map_all_json_value_codecs_for_scalars_ranges_lengths_records_nullable_and_declared() {
    let schema = SchemaFixture::parse(
        "enum Kind { A, B }\nstruct Child { v: u32 }\nstruct Codecs {\n    b: bool,\n    ch: char,\n    s: string,\n    vs: string(1..=4),\n    by: bytes,\n    vb: bytes(1..=3),\n    u: u32,\n    f: f32,\n    f32k: fixed32,\n    f64k: fixed64,\n    rng: u8(1..=5),\n    l: list<u32>,\n    ll: list<u32>(1..=4),\n    rec: record<string, u32>,\n    erec: record<Kind, u32>,\n    nv: u32?,\n    ns: string?,\n    st: Child,\n    en: Kind\n}",
    );
    let text = Support::struct_text(&schema, &AdditionTable::EMPTY, "Codecs");

    for snippet in [
        "IJsonCodec<bool> JsonBCodec = global::Typeport.Typecast.Json.Values.JsonValue.Bool;",
        "IJsonCodec<int> JsonChCodec = global::Typeport.Typecast.Json.Values.JsonValue.Char;",
        "IJsonCodec<string> JsonSCodec = global::Typeport.Typecast.Json.Values.JsonValue.String;",
        "JsonValue.CreateLengthCheck(global::Typeport.Typecast.Json.Values.JsonValue.String, 1L, 4L, null)",
        "IJsonCodec<byte[]> JsonByCodec = global::Typeport.Typecast.Json.Values.JsonValue.Bytes;",
        "JsonValue.CreateLengthCheck(global::Typeport.Typecast.Json.Values.JsonValue.Bytes, 1L, 3L)",
        "JsonUCodec = global::Typeport.Typecast.Json.Values.JsonValue.U32;",
        "JsonFCodec = global::Typeport.Typecast.Json.Values.JsonValue.F32;",
        "JsonF32kCodec = global::Typeport.Typecast.Json.Values.JsonValue.U32;",
        "JsonF64kCodec = global::Typeport.Typecast.Json.Values.JsonValue.U64;",
        "JsonValue.CreateRangeCheck(global::Typeport.Typecast.Json.Values.JsonValue.U8, (byte)(1L), (byte)(5L))",
        "JsonLCodec = global::Typeport.Typecast.Json.Values.JsonValue.CreateList(global::Typeport.Typecast.Json.Values.JsonValue.U32);",
        "JsonLlCodec = global::Typeport.Typecast.Json.Values.JsonValue.CreateLengthCheck(global::Typeport.Typecast.Json.Values.JsonValue.CreateList(global::Typeport.Typecast.Json.Values.JsonValue.U32), 1L, 4L);",
        "JsonRecCodec = global::Typeport.Typecast.Json.Values.JsonValue.CreateRecord(global::Typeport.Typecast.Json.Values.JsonValue.StringKey, global::Typeport.Typecast.Json.Values.JsonValue.U32);",
        "JsonErecCodec = global::Typeport.Typecast.Json.Values.JsonValue.CreateRecord(KindCodec.Json, global::Typeport.Typecast.Json.Values.JsonValue.U32);",
        "JsonEnCodec = KindCodec.Json;",
        "JsonValue.CreateNullableValue(global::Typeport.Typecast.Json.Values.JsonValue.U32)",
        "JsonValue.CreateNullableReference(global::Typeport.Typecast.Json.Values.JsonValue.String)",
        "new global::Typeport.Typecast.Json.Values.JsonCodec<Child>(ChildCodec.Write, ChildCodec.Read)",
    ] {
        assert!(text.contains(snippet), "missing {snippet:?} in {text}");
    }
}

#[test]
fn should_wrap_cross_minor_imported_field_types_in_json_import_codec() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema(
        "level",
        &[
            ("1.0", "struct Limit { a: u8 }"),
            ("1.1", "struct Limit { a: u8, b: u8 = 1 }"),
        ],
    );

    let mut library = root.library();
    let versions = library
        .build_versions::<Schema>(
            "settings",
            &[
                (
                    Version::new(1, 0),
                    "use level 1.0;\nstruct S { limit: Limit }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0;\nstruct S { limit: Limit }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1;\nstruct S { limit: Limit }",
                ),
            ],
        )
        .expect("importer versions build");
    let version = versions.latest().expect("latest");
    let text = Support::struct_text(&version.definition, &version.additions, "S");

    assert!(
        text.contains("new global::Typeport.Typecast.Json.Values.JsonImportCodec<Limit>(new global::Typeport.Typecast.Json.Values.JsonCodec<Limit>(LimitCodec.Write, LimitCodec.Read), 0, 0, 1);"),
        "{text}"
    );
}

#[test]
fn should_generate_union_dispatch_loop_duplicate_skip_and_variant_count_checks() {
    let schema = SchemaFixture::parse("union U { None, Val(u32), Pair { x: u32 } }");
    let text = Support::union_text(&schema, &AdditionTable::EMPTY, "U");

    assert!(
        text.contains("case U.None variant: NoneCodec.Write(writer, variant); return;"),
        "{text}"
    );
    assert!(
        text.contains("case U.Val variant: ValCodec.Write(writer, variant); return;"),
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
    assert!(text.contains("var scope = reader.BeginObject();"), "{text}");
    assert!(text.contains("U? value = null;"), "{text}");
    assert!(text.contains("if (value != null)\n        {\n            reader.Skip();\n            continue;\n        }"), "{text}");
    assert!(
        text.contains("case \"None\": value = NoneCodec.Read(reader); break;"),
        "{text}"
    );
    assert!(
        text.contains("case \"Val\": value = ValCodec.Read(reader); break;"),
        "{text}"
    );
    assert!(
        text.contains("case \"Pair\": value = PairCodec.Read(reader); break;"),
        "{text}"
    );
    assert!(
        text.contains("default: throw reader.FailUnknownVariant(key, \"U\");"),
        "{text}"
    );
    assert!(text.contains("return scope.Count == 1 && value != null ? value : throw reader.FailVariantCount(scope.Offset);"), "{text}");
}

#[test]
fn should_generate_unit_value_and_fields_variant_members_with_minor_guards() {
    let schema = SchemaFixture::parse(
        "union U { Num(u32), Bounded(u8(1..=3)), Pair { x: u32, label: string = \"d\" }, Empty }",
    );
    let additions = AdditionTable::EMPTY;

    let unit_text = Support::variant_text(&schema, &additions, "U", "Empty");

    assert!(
        unit_text.contains("writer.WriteKey(\"Empty\");"),
        "{unit_text}"
    );
    assert!(unit_text.contains("return new U.Empty();"), "{unit_text}");
    assert!(!unit_text.contains("JsonValueCodec"), "{unit_text}");

    let num_text = Support::variant_text(&schema, &additions, "U", "Num");

    assert!(
        num_text.contains("JsonValueCodec.Write(writer, value.Value);"),
        "{num_text}"
    );
    assert!(
        num_text.contains("return new U.Num(JsonValueCodec.Read(reader));"),
        "{num_text}"
    );

    let bounded_text = Support::variant_text(&schema, &additions, "U", "Bounded");

    assert!(
        bounded_text.contains("JsonValue.CreateRangeCheck("),
        "{bounded_text}"
    );

    let pair_text = Support::variant_text(&schema, &additions, "U", "Pair");

    assert!(
        pair_text.contains(r#"return new U.Pair(fieldX, hasfieldLabel ? fieldLabel : "d");"#),
        "{pair_text}"
    );
    assert!(pair_text.contains("writer.WriteKey(\"x\");"), "{pair_text}");

    let mut minor_additions = AdditionTable::default();

    minor_additions.set_variant(SchemaFixture::variant_id(&schema, "U", "Empty"), 3);

    let guarded = Support::variant_text(&schema, &minor_additions, "U", "Empty");

    assert!(guarded.contains(r#"if (writer.Minor < 3)
    {
        throw new global::Typeport.Typecast.Json.Errors.JsonEncodeException(global::Typeport.Typecast.Json.Errors.JsonEncodeFailure.Unavailable);
    }
    writer.BeginObject();
    writer.WriteKey("Empty");"#), "{guarded}");
    assert!(!unit_text.contains("writer.Minor <"), "{unit_text}");
}

#[test]
fn should_emit_enumeration_additions_and_texts_arguments_only_when_present_and_ordered() {
    let plain = SchemaFixture::parse("enum Plain { A, B }");
    let plain_text = Support::enum_text(&plain, &AdditionTable::EMPTY, "Plain");

    assert!(
        plain_text.contains("(EnumType, value => (uint)value, value => (Plain)value)"),
        "{plain_text}"
    );
    assert!(!plain_text.contains("additions:"), "{plain_text}");
    assert!(!plain_text.contains("texts:"), "{plain_text}");

    let one_addition = SchemaFixture::parse("enum Code { A = 5, B = 8 }");
    let mut additions = AdditionTable::default();

    additions.set_member(SchemaFixture::member_id(&one_addition, "Code", "B"), 2);

    let with_additions = Support::enum_text(&one_addition, &additions, "Code");

    assert!(with_additions.contains("additions: new global::System.Collections.Generic.Dictionary<uint, ushort> { [8u] = 2 }"), "{with_additions}");
    assert!(!with_additions.contains("texts:"), "{with_additions}");

    let tagged = SchemaFixture::parse(
        "tag json_name: string on member;\nenum Named { PlainName, @json_name(\"custom\") SpecialName }",
    );
    let tagged_text = Support::enum_text(&tagged, &AdditionTable::EMPTY, "Named");

    assert!(tagged_text.contains("texts: new global::System.Collections.Generic.Dictionary<uint, string> { [0u] = \"PlainName\", [1u] = \"custom\" }"), "{tagged_text}");
    assert!(!tagged_text.contains("additions:"), "{tagged_text}");

    let both_schema = SchemaFixture::parse(
        "const tag kebab_case on enum;\n@kebab_case enum Both { FirstOne = 3, SecondOne = 7 }",
    );
    let mut both_additions = AdditionTable::default();

    both_additions.set_member(
        SchemaFixture::member_id(&both_schema, "Both", "SecondOne"),
        4,
    );

    let both_text = Support::enum_text(&both_schema, &both_additions, "Both");

    assert!(both_text.contains("[3u] = \"first-one\""), "{both_text}");
    assert!(both_text.contains("[7u] = \"second-one\""), "{both_text}");

    let additions_pos = both_text.find("additions:").expect("additions arg");
    let texts_pos = both_text.find("texts:").expect("texts arg");

    assert!(additions_pos < texts_pos, "{both_text}");
}
