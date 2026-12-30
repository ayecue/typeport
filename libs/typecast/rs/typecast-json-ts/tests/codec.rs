use std::path::Path;

use typecast_json_ts::{JSON_READER, JSON_WRITER, TYPECAST_JSON};
use typedef_schema::{AdditionTable, Schema, Version, VersionHistory};
use typedef_test_support::{SchemaFixture, TempRoot};
use typedef_ts::RuntimeSymbol;

use crate::support::Support;

#[test]
fn should_expose_json_runtime_package_and_reader_writer_symbols() {
    assert_eq!(TYPECAST_JSON, "@typeport/typecast-json");

    let writer: RuntimeSymbol = JSON_WRITER;
    let reader: RuntimeSymbol = JSON_READER;

    assert_eq!(
        (writer.package, writer.name, writer.type_only),
        (TYPECAST_JSON, "JsonWriter", false)
    );
    assert_eq!(
        (reader.package, reader.name, reader.type_only),
        (TYPECAST_JSON, "JsonReader", false)
    );
}

#[test]
fn should_emit_json_field_entries_with_key_rules_previous_key_mandatory_and_added_minor() {
    let mut schema = SchemaFixture::parse(
        "tag json_name: string on field;\nstruct Sample { plain_name: string, @json_name(\"$custom\") special_field: u32, renamed_field: u32, opt?: u32, with_default: u32 = 3, later?: string }",
    );

    SchemaFixture::field_mut(&mut schema, "Sample", "renamed_field").previous_name =
        Some("old_key".to_owned());

    let mut additions = AdditionTable::default();

    additions.set_field(SchemaFixture::field(&schema, "Sample", "later").id, 2);

    let text = Support::generate_text(&schema, &additions, "sample");
    let members = Support::json_members(&text, "Sample");

    assert!(
        text.lines().any(|line| line == r#"import { JsonReader, JsonStruct, JsonValue, JsonWriter, type JsonFieldEntry } from "@custom/json";"#),
        "{text}"
    );
    for entry in [
        r#"{ property: "plainName", codec: JsonValue.string, mandatory: true }"#,
        r#"{ property: "specialField", key: "$custom", codec: JsonValue.u32, mandatory: true }"#,
        r#"{ property: "renamedField", previousKey: "oldKey", codec: JsonValue.u32, mandatory: true }"#,
        r#"{ property: "opt", codec: JsonValue.u32 }"#,
        r#"{ property: "withDefault", codec: JsonValue.u32 }"#,
        r#"{ property: "later", codec: JsonValue.string, addedMinor: 2 }"#,
    ] {
        assert!(members.contains(entry), "missing {entry} in {members}");
    }
}

#[test]
fn should_distinguish_flattened_struct_entries_from_enumeration_entries() {
    let schema = SchemaFixture::parse(
        "struct Inner { x: u32 }\nenum Kind { A, B }\nstruct Outer { flatten inner: Inner, kind: Kind }",
    );
    let text = Support::generate_text(&schema, &AdditionTable::EMPTY, "outer");
    let members = Support::json_members(&text, "Outer");

    assert!(members.contains(r#"[{ property: "inner", flatten: () => Inner }, { property: "kind", codec: JsonValue.createEnumeration("Kind", () => Kind), mandatory: true }];"#), "{members}");
}

#[test]
fn should_emit_fill_entries_for_constant_copy_and_map_forms() {
    let history = VersionHistory::<Schema>::load(
        &Path::new(env!("TYPEPORT_TESTS")).join("typedef/fixtures/fill"),
    )
    .expect("the fill fixture loads");
    let version = history.latest().expect("a version");
    let text = Support::generate_text(&version.definition, &version.additions, "fill");
    let members = Support::json_members(&text, "Task");

    for entry in [
        r#"property: "owner", codec: JsonValue.string, mandatory: true, fill: { copy: "client" }, addedMinor: 1"#,
        r#"property: "priority", codec: JsonValue.u8, mandatory: true, fill: { map: "level", values: [[Level.Low, 1], [Level.High, 2]] }, addedMinor: 1"#,
        r#"property: "retries", codec: JsonValue.u8, mandatory: true, fill: { constant: 3 }, addedMinor: 1"#,
        r#"property: "effort", codec: JsonValue.u8, mandatory: true, fill: { map: "isUrgent", values: [[true, 8], [false, 5]] }, addedMinor: 1"#,
    ] {
        assert!(members.contains(entry), "missing {entry} in {members}");
    }
}

#[test]
fn should_map_json_value_factories_for_scalars_bounds_lists_maps_nullable_and_declared_types() {
    let schema = SchemaFixture::parse(
        "enum Kind { A, B }\nstruct Child { v: u32 }\nstruct M {\n    b: bool,\n    c: char,\n    s: string,\n    vs: string(1..=4),\n    by: bytes,\n    vb: bytes(2..),\n    u: u32,\n    f32a: fixed32,\n    f64a: fixed64,\n    fl: f32,\n    rng: u8(1..=5),\n    big: u64(0..=100),\n    l: list<u32>,\n    ll: list<u32>(1..=4),\n    rec: record<string, u32>,\n    map: record<Kind, u32>,\n    brec: record<string, u32>(1..=3),\n    nv: u32?,\n    ns: string?,\n    child: Child,\n    kind: Kind\n}",
    );
    let text = Support::generate_text(&schema, &AdditionTable::EMPTY, "codecs");

    let members = Support::json_members(&text, "M");

    for (field, codec) in [
        ("b", "bool"),
        ("c", "char"),
        ("s", "string"),
        ("vs", "createLengthCheck(JsonValue.string, 1, 4)"),
        ("by", "bytes"),
        ("vb", "createLengthCheck(JsonValue.bytes, 2, Infinity)"),
        ("u", "u32"),
        ("f32a", "u32"),
        ("f64a", "u64"),
        ("fl", "f32"),
        ("rng", "createRangeCheck(JsonValue.u8, 1, 5)"),
        ("big", "createRangeCheck(JsonValue.u64, 0n, 100n)"),
        ("l", "createList(JsonValue.u32)"),
        (
            "ll",
            "createLengthCheck(JsonValue.createList(JsonValue.u32), 1, 4)",
        ),
        ("rec", "createRecord(JsonValue.string, JsonValue.u32)"),
        (
            "map",
            r#"createMap(JsonValue.createEnumeration("Kind", () => Kind), JsonValue.u32)"#,
        ),
        (
            "brec",
            "createLengthCheck(JsonValue.createRecord(JsonValue.string, JsonValue.u32), 1, 3)",
        ),
        ("nv", "createNullable(JsonValue.u32)"),
        ("ns", "createNullable(JsonValue.string)"),
        ("child", "createDeclaredCodec(() => Child)"),
        ("kind", r#"createEnumeration("Kind", () => Kind)"#),
    ] {
        let entry = format!(r#"property: "{field}", codec: JsonValue.{codec},"#);

        assert!(members.contains(&entry), "missing {entry} in {members}");
    }
}

#[test]
fn should_strip_import_alias_in_enumeration_codec_name_and_wrap_cross_minor_imports() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema(
        "level",
        &[
            ("1.0", "enum Level { Low, High }\nstruct Limit { a: u8 }"),
            (
                "1.1",
                "enum Level { Low, High, Max }\nstruct Limit { a: u8, b: u8 = 1 }",
            ),
        ],
    );

    let mut library = root.library();
    let versions = library
        .build_versions::<Schema>(
            "settings",
            &[
                (
                    Version::new(1, 0),
                    "use level 1.0 as l;\nstruct S { limit: l.Limit, level: l.Level }",
                ),
                (
                    Version::new(1, 1),
                    "use level 1.0 as l;\nstruct S { limit: l.Limit, level: l.Level }",
                ),
                (
                    Version::new(1, 2),
                    "use level 1.1 as l;\nstruct S { limit: l.Limit, level: l.Level }",
                ),
            ],
        )
        .expect("importer versions build");
    let version = versions.latest().expect("latest");
    let text = Support::generate_text(&version.definition, &version.additions, "settings");

    let members = Support::json_members(&text, "S");

    assert!(members.contains("JsonValue.createImport(JsonValue.createDeclaredCodec(() => TypeportL.Limit), [ 0, 0, 1 ])"), "{members}");
    assert!(members.contains(r#"JsonValue.createImport(JsonValue.createEnumeration("Level", () => TypeportL.Level), [ 0, 0, 1 ])"#), "{members}");
}

#[test]
fn should_generate_struct_members_with_empty_and_nonempty_bodies_and_message_names() {
    let schema = SchemaFixture::parse("struct Empty {} struct Full { a: u32 }");
    let text = Support::generate_text(&schema, &AdditionTable::EMPTY, "messages");

    for (name, fields, body) in [
        ("Empty", "[]", "{}"),
        (
            "Full",
            r#"[{ property: "a", codec: JsonValue.u32, mandatory: true }]"#,
            "this[BODY]",
        ),
    ] {
        let members = Support::json_members(&text, name);

        assert_eq!(
            members,
            format!(
                "static readonly jsonFields: ReadonlyArray<JsonFieldEntry> = {fields}; \
             static readonly jsonStruct: JsonStruct<{name}> = new JsonStruct(this, \"{name}\"); \
             writeJson(writer: JsonWriter): void {{ {name}.jsonStruct.write(writer, {body}); }} \
             static readJson(reader: JsonReader): {name} {{ return {name}.jsonStruct.read(reader); }}"
            )
        );
    }
}

#[test]
fn should_generate_union_json_union_map_and_variant_payload_members() {
    let schema = SchemaFixture::parse(
        "const tag kebab_case on union;\n@kebab_case union Wire { EmptyCase, StructCase { my_field: u32 }, ValueCase(u32) }",
    );
    let mut additions = AdditionTable::default();

    additions.set_variant(SchemaFixture::variant_id(&schema, "Wire", "ValueCase"), 2);

    let text = Support::generate_text(&schema, &additions, "wire");

    for snippet in [
        r#"jsonUnion: JsonUnion<Wire> = new JsonUnion<Wire>("Wire","#,
        r#""empty-case": (payload) => Wire.EmptyCase.readJsonVariant(payload)"#,
        r#""value-case": (payload) => Wire.ValueCase.readJsonVariant(payload)"#,
        r#""struct-case": (payload) => Wire.StructCase.readJsonVariant(payload)"#,
        "abstract writeJson(writer: JsonWriter): void;",
        r#"Wire.jsonUnion.writeUnit(writer, "empty-case");"#,
        r#"Wire.jsonUnion.writeValue(writer, "value-case", JsonValue.u32, this[BODY].value, 2);"#,
        r#"Wire.jsonUnion.writeFields(writer, "struct-case", Wire.StructCase.jsonStruct, this[BODY]);"#,
        r#"Wire.jsonUnion.readUnit(payload, "EmptyCase");"#,
        "return Wire.jsonUnion.read(reader);",
    ] {
        assert!(text.contains(snippet), "missing {snippet} in {text}");
    }
}

#[test]
fn should_emit_enumeration_additions_and_texts_consts_only_when_needed_and_ordered() {
    let plain = SchemaFixture::parse("enum Plain { A, B }");
    let plain_text = Support::generate_text(&plain, &AdditionTable::EMPTY, "plain");

    assert!(!plain_text.contains("jsonAdditions"), "{plain_text}");
    assert!(!plain_text.contains("jsonTexts"), "{plain_text}");

    let minor_schema = SchemaFixture::parse("enum Code { A = 5, B = 9 }");
    let mut additions = AdditionTable::default();

    additions.set_member(SchemaFixture::member_id(&minor_schema, "Code", "B"), 3);

    let minor_text = Support::generate_text(&minor_schema, &additions, "code");

    assert!(
        minor_text.contains(
            "export const jsonAdditions: ReadonlyMap<number, number> = new Map([[9, 3]]);"
        ),
        "{minor_text}"
    );
    assert!(!minor_text.contains("jsonTexts"), "{minor_text}");

    let tagged = SchemaFixture::parse(
        "tag json_name: string on member;\nenum Tagged { Normal, @json_name(\"custom-value\") Named }",
    );
    let tagged_text = Support::generate_text(&tagged, &AdditionTable::EMPTY, "tagged");

    assert!(tagged_text.contains(r#"export const jsonTexts: ReadonlyMap<number, string> = new Map([[0, "Normal"], [1, "custom-value"]]);"#), "{tagged_text}");
    assert!(!tagged_text.contains("jsonAdditions"), "{tagged_text}");

    let both = SchemaFixture::parse(
        "tag json_name: string on member;\nenum Both { @json_name(\"x\") A = 4, B = 8 }",
    );
    let mut both_additions = AdditionTable::default();

    both_additions.set_member(SchemaFixture::member_id(&both, "Both", "B"), 2);

    let both_text = Support::generate_text(&both, &both_additions, "both");

    assert!(both_text.contains("export const jsonAdditions: ReadonlyMap<number, number> = new Map([[8, 2]]);\n  export const jsonTexts: ReadonlyMap<number, string> = new Map([[4, \"x\"], [8, \"B\"]]);"), "{both_text}");
}
