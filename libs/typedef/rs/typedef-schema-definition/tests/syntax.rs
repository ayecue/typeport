use typedef_schema_definition::{Literal, Payload, Schema, TagPlace, TypeKind, TypeRef};

use crate::support::{SETTINGS, expect_error};

#[test]
fn should_parse_the_items_of_a_schema() {
    let schema = Schema::parse(SETTINGS).unwrap();

    let names: Vec<&str> = schema
        .types()
        .iter()
        .map(|declaration| declaration.name.as_str())
        .collect();

    assert_eq!(names, ["Level", "Settings", "Output"]);
    assert_eq!(schema.constants()[0].name, "MAX_CHARS");
    assert_eq!(schema.tags()[0].places, [TagPlace::Field, TagPlace::Member]);
}

#[test]
fn should_parse_fields_with_their_docs_tags_and_defaults() {
    let schema = Schema::parse(SETTINGS).unwrap();
    let Some(TypeKind::Struct { fields, .. }) = schema
        .find_declaration("Settings")
        .map(|declaration| &declaration.kind)
    else {
        panic!("`Settings` is a struct");
    };

    let name = &fields[0];

    assert_eq!(name.docs.lines(), ["The name shown to users."]);
    assert!(name.tags.has("hint"));
    assert_eq!(name.default, Some(Literal::Text("tool".to_owned())));
    assert!(fields[2].optional);
    assert!(
        matches!(&fields[3].ty, TypeRef::Record { key, value, .. } if key.is_any_string() && matches!(**value, TypeRef::List(..)))
    );
}

#[test]
fn should_parse_each_kind_of_variant() {
    let schema = Schema::parse(SETTINGS).unwrap();
    let Some(TypeKind::Union(variants)) = schema
        .find_declaration("Output")
        .map(|declaration| &declaration.kind)
    else {
        panic!("`Output` is a union");
    };

    let payloads: Vec<&str> = variants
        .iter()
        .map(|variant| match variant.payload {
            Payload::Unit => "unit",
            Payload::Value(_) => "value",
            Payload::Fields(_) => "fields",
        })
        .collect();

    assert_eq!(payloads, ["value", "fields", "unit"]);
}

#[test]
fn should_reject_an_item_of_a_language_built_on_the_schema() {
    let message = expect_error(Schema::parse("protocol P = \"p\" {}"));

    assert_eq!(
        message,
        "1:1: expected `use`, `const`, `tag`, `struct`, `union` or `enum`, found `protocol`"
    );
}

#[test]
fn should_reject_a_tag_on_a_place_of_a_language_built_on_the_schema() {
    let message = expect_error(Schema::parse("tag note on message;"));

    assert_eq!(
        message,
        "1:13: `message` isn't a place for tags; use one of `field`, `struct`, `union`, `variant`, `enum`, `member`"
    );
}

#[test]
fn should_read_doc_comments_but_not_plain_or_four_slash_comments() {
    let schema = Schema::parse("// plain\n//// banner\n/// The struct.\nstruct A {}").unwrap();

    assert_eq!(schema.types()[0].docs.lines(), ["The struct."]);
}

#[test]
fn should_read_escapes_in_strings() {
    let schema = Schema::parse(r#"struct A { b: string = "say \"hi\" \\ bye" }"#).unwrap();
    let TypeKind::Struct { fields, .. } = &schema.types()[0].kind else {
        panic!("`A` is a struct");
    };

    assert_eq!(
        fields[0].default,
        Some(Literal::Text(r#"say "hi" \ bye"#.to_owned()))
    );
}

#[test]
fn should_reject_invalid_strings_and_characters() {
    let sources = [
        r#"struct A { b: string = "\n" }"#,
        "struct A { b: string = \"open\n}",
        "struct A { b: string = \"é\" # }",
    ];

    let messages = sources.map(|source| expect_error(Schema::parse(source)));

    assert_eq!(
        messages,
        [
            r#"1:24: only `\"` and `\\` are valid escapes in a string"#,
            "1:24: unclosed string",
            "1:28: unexpected character `#`",
        ]
    );
}
