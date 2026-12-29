use typedef_schema_definition::{NameCase, NumberKind, Schema, TypeRef, Value};

use crate::support::{SETTINGS, expect_error};

#[test]
fn should_resolve_defaults_through_constants() {
    let schema = Schema::parse(SETTINGS).unwrap();
    let declaration = schema.find_declaration("Settings").unwrap();
    let typedef_schema_definition::TypeKind::Struct { fields, .. } = &declaration.kind else {
        panic!("`Settings` is a struct");
    };

    let defaults: Vec<Option<Value>> = fields
        .iter()
        .map(|field| schema.resolve_default(field))
        .collect();

    assert_eq!(
        defaults,
        [
            Some(Value::Text("tool".to_owned())),
            Some(Value::Integer(160_000)),
            None,
            None,
        ]
    );
}

#[test]
fn should_reject_a_type_declared_twice() {
    let message = expect_error(Schema::parse("struct A {}\nenum A { B }"));

    assert_eq!(message, "2:1: `A` is declared twice");
}

#[test]
fn should_reject_an_undeclared_type() {
    let message = expect_error(Schema::parse("struct A { b: B }"));

    assert_eq!(message, "1:12: no type `B` is declared");
}

#[test]
fn should_reject_a_struct_that_contains_itself() {
    let message = expect_error(Schema::parse("struct A { b: B }\nstruct B { a: A }"));

    assert_eq!(
        message,
        "1:1: the type `A` contains itself; wrap the reference in a `list` or `record`"
    );
}

#[test]
fn should_report_the_first_cycle_after_shared_fields() {
    let message = expect_error(Schema::parse(
        "union Root { Pair { left: Leaf, right: Leaf }, First(A), Second(B) }\n\
         struct Leaf { value: u8 }\n\
         struct A { children: list<A>, next: A? }\n\
         struct B { next: B }",
    ));

    assert_eq!(
        message,
        "3:1: the type `A` contains itself; wrap the reference in a `list` or `record`"
    );
}

#[test]
fn should_reject_a_default_out_of_its_bounds() {
    let message = expect_error(Schema::parse("struct A { b: u8(1..=9) = 10 }"));

    assert!(message.starts_with("1:12: "), "{message}");
}

#[test]
fn should_tell_the_case_of_names() {
    let cases = [
        (NameCase::Pascal, "MaxChars"),
        (NameCase::Snake, "max_chars"),
        (NameCase::CapitalizedSnake, "MAX_CHARS"),
    ];

    let matches: Vec<[bool; 3]> = cases
        .iter()
        .map(|(case, _)| cases.map(|(_, name)| case.matches(name)))
        .collect();

    assert_eq!(
        matches,
        [
            [true, false, false],
            [false, true, false],
            [false, false, true]
        ]
    );
}

#[test]
fn should_accept_strings_and_enumerations_as_record_keys() {
    let schema = Schema::parse(
        "enum Level { Warning }\nstruct A { by_level: record<Level, u8>, by_name: record<string(1..=8), u8> }",
    )
    .unwrap();
    let typedef_schema_definition::TypeKind::Struct { fields, .. } =
        &schema.find_declaration("A").unwrap().kind
    else {
        panic!("`A` is a struct");
    };

    let keywords: Vec<String> = fields.iter().map(|field| field.ty.keyword()).collect();

    assert_eq!(keywords, ["record<Level, u8>", "record<string, u8>"]);
}

#[test]
fn should_reject_a_record_key_that_is_neither_a_string_nor_an_enumeration() {
    let messages = [
        "struct A { b: record<u8, u8> }",
        "enum E { F }\nstruct A { b: record<E?, u8> }",
        "struct S {}\nstruct A { b: record<S, u8> }",
    ]
    .map(|source| expect_error(Schema::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: the keys of a record must be `string` or an enumeration, not u8",
            "2:12: the keys of a record must be `string` or an enumeration, not E?",
            "2:12: the keys of a record must be `string` or an enumeration, not S",
        ]
    );
}

#[test]
fn should_resolve_list_and_record_defaults() {
    let schema = Schema::parse(
        r#"enum Level { Warning, Error }
struct A {
    extensions: list<string> = ["src", "gs"],
    levels: record<Level, u8> = { Error: 2 },
    names: record<string?> = { "a b": null },
}"#,
    )
    .unwrap();
    let typedef_schema_definition::TypeKind::Struct { fields, .. } =
        &schema.find_declaration("A").unwrap().kind
    else {
        panic!("`A` is a struct");
    };

    let defaults: Vec<Option<Value>> = fields
        .iter()
        .map(|field| schema.resolve_default(field))
        .collect();

    assert_eq!(
        defaults,
        [
            Some(Value::List(vec![
                Value::Text("src".to_owned()),
                Value::Text("gs".to_owned()),
            ])),
            Some(Value::Record(vec![(
                Value::Member {
                    name: "Error".to_owned(),
                    value: 1,
                },
                Value::Integer(2),
            )])),
            Some(Value::Record(vec![(
                Value::Text("a b".to_owned()),
                Value::Null
            )])),
        ]
    );
}

#[test]
fn should_reject_list_and_record_defaults_that_break_their_type() {
    let messages = [
        "struct A { b: list<u8> = [1, \"x\"] }",
        "struct A { b: list<u8>(..=1) = [1, 2] }",
        "struct A { b: record<u8> = { \"a\": 1, \"a\": 2 } }",
        "enum E { F }\nstruct A { b: record<E, u8> = { G: 1 } }",
    ]
    .map(|source| expect_error(Schema::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: invalid default for `b`: expected a value of type u8 (item 1)",
            "1:12: invalid default for `b`: the list has 2 items, but the allowed count is ..=1",
            "1:12: invalid default for `b`: the key \"a\" appears twice",
            "2:12: invalid default for `b`: `E` has no member `G` (item 0)",
        ]
    );
}

#[test]
fn should_list_the_fields_a_struct_extends_first() {
    let schema = Schema::parse(
        "struct A { a: u8 }\nstruct B extends A { b: u8 }\nstruct C extends B { flatten d: D }\nstruct D { e: u8 }",
    )
    .unwrap();
    let declaration = schema.find_declaration("C").unwrap();

    let names = |fields: Vec<&typedef_schema_definition::Field>| -> Vec<String> {
        fields.iter().map(|field| field.name.clone()).collect()
    };

    assert_eq!(
        names(schema.resolve_struct_fields(declaration)),
        ["a", "b", "d"]
    );
    assert_eq!(
        names(schema.resolve_struct_properties(declaration)),
        ["a", "b", "e"]
    );
    assert_eq!(
        schema
            .find_parent(declaration)
            .map(|parent| parent.name.as_str()),
        Some("B")
    );
    assert!(schema.has_extensions(schema.find_declaration("A").unwrap()));
}

#[test]
fn should_reject_an_invalid_struct_extension() {
    let messages = [
        "struct B extends A { b: u8 }",
        "enum A { X }\nstruct B extends A { b: u8 }",
        "struct A extends B {}\nstruct B extends A {}",
        "struct A { a: u8 }\nstruct B extends A { a: u8 }",
        "struct A { b: list<B>, c: B? }\nstruct B extends A {}",
    ]
    .map(|source| expect_error(Schema::parse(source)));

    assert_eq!(
        messages,
        [
            "1:1: no type `A` is declared",
            "2:1: the struct `B` extends `A`, which isn't a struct",
            "1:1: the struct `A` extends itself, directly or through another struct",
            "2:22: the field `a` is declared twice",
            "2:1: the type `B` contains itself; wrap the reference in a `list` or `record`",
        ]
    );
}

#[test]
fn should_declare_the_overlay_of_each_struct_a_field_tagged_overlay_holds() {
    let schema = Schema::parse(
        "use typedef 1.0;\nstruct A { a: u8 = 1, b?: B }\nstruct B { c: string = \"\" }\nstruct P { @overlay a: A? }",
    )
    .unwrap();
    let overlay = schema.find_declaration("AOverlay").unwrap();

    let fields = schema.resolve_struct_fields(overlay);

    assert_eq!(overlay.overlay.as_deref(), Some("A"));
    assert!(schema.find_declaration("BOverlay").is_some());
    assert!(
        fields
            .iter()
            .all(|field| field.optional && field.default.is_none())
    );
    assert!(matches!(fields[0].ty, TypeRef::Number(NumberKind::U8, _)));
    assert_eq!(fields[1].ty, TypeRef::Declaration("BOverlay".to_owned()));
}

#[test]
fn should_declare_the_overlay_of_a_struct_tagged_overlay() {
    let schema = Schema::parse("use typedef 1.0;\n@overlay\nstruct A { a: u8 = 1 }").unwrap();

    assert_eq!(
        schema
            .find_declaration("AOverlay")
            .unwrap()
            .overlay
            .as_deref(),
        Some("A")
    );
}

#[test]
fn should_write_the_members_and_variants_of_a_kebab_case_declaration_in_kebab_case() {
    let schema = Schema::parse(
        "use typedef 1.0;\n@kebab_case\nenum E { NumberLiterals }\nenum F { NumberLiterals }\n@kebab_case\nunion U { SetName(string) }",
    )
    .unwrap();
    let text = |declaration: &str, name: &str| {
        schema
            .find_declaration(declaration)
            .unwrap()
            .to_item_text(name)
    };

    assert_eq!(text("E", "NumberLiterals"), "number-literals");
    assert_eq!(text("F", "NumberLiterals"), "NumberLiterals");
    assert_eq!(text("U", "SetName"), "set-name");
}

#[test]
fn should_write_a_member_or_variant_with_a_json_name_as_its_text() {
    let schema = Schema::parse(
        "use typedef 1.0;\n@kebab_case\nenum E { NumberLiterals, @json_name(\"In-Game\") InGame }\nunion U { @json_name(\"set\") SetName(string) }",
    )
    .unwrap();
    let declaration = |name: &str| schema.find_declaration(name).unwrap();

    assert_eq!(declaration("E").to_item_text("InGame"), "In-Game");
    assert_eq!(
        declaration("E").to_item_text("NumberLiterals"),
        "number-literals"
    );
    assert_eq!(declaration("U").to_item_text("SetName"), "set");
    assert!(declaration("U").has_custom_item_text());
}

#[test]
fn should_reject_struct_defaults_of_a_struct_with_a_required_field() {
    assert_eq!(
        expect_error(Schema::parse("struct A { a: u8 }\nstruct B { a: A = {} }")),
        "2:12: invalid default for `a`: `{}` is the defaults of `A`, but its field `a` has no default and isn't optional"
    );
    assert_eq!(
        expect_error(Schema::parse(
            "struct A { a: u8 = 1 }\nstruct B { a: A = { a: 2 } }"
        )),
        "2:12: invalid default for `a`: a default of `A` is `{}`, the defaults of its fields; field values are written in tags only"
    );
}

#[test]
fn should_reject_kebab_case_on_a_struct() {
    assert_eq!(
        expect_error(Schema::parse(
            "use typedef 1.0;\n@kebab_case\nstruct S { a: u8 }"
        )),
        "2:1: the tag `kebab_case` can't be used on a `struct`; it is declared for `enum`, `union`"
    );
}

#[test]
fn should_reject_an_invalid_overlay() {
    let messages = [
        "struct P { @overlay a: u8 }",
        "use typedef 2.0;",
        "use typedef 1.0;\nstruct P { @overlay a: u8 }",
        "use typedef 1.0;\nstruct A {}\nstruct AOverlay {}\nstruct P { @overlay a: A }",
        "use typedef 1.0;\nstruct A { b?: B? }\nstruct B {}\nstruct P { @overlay a: A }",
        "use typedef 1.0;\nstruct A { b?: B }\nstruct B { c: u8 }\nstruct P { @overlay a: A }",
    ]
    .map(|source| expect_error(Schema::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: the tag `overlay` isn't declared; declare it as `tag overlay: Type on field;`",
            "1:1: `use typedef` requires version 1.0, which declares typedef's generator tags",
            "2:21: the field `a` is tagged `overlay`, so its type must be a struct, nullable or not",
            "3:1: `AOverlay` is declared, but `@overlay` declares the overlay of `A` by that name",
            "2:12: the field `b` of `A` is optional and nullable, which its overlay cannot distinguish; make it either optional or nullable",
            "2:12: the field `b` of `A` is optional or nullable, so its overlay builds a `B` from defaults; give every field of `B` a default or make it optional",
        ]
    );
}

#[test]
fn should_check_a_constant_default_against_the_bounds_of_its_field() {
    let schema = Schema::parse("const C: u8 = 0;\nstruct A { b: u8(1..) = C }");

    assert!(schema.is_err(), "the default `C` is below the bound of `b`");
}

#[test]
fn should_give_lists_of_different_texts_different_canonical_texts() {
    let schema = Schema::parse(
        "struct A { b: list<string> = [\"a\", \"b\"] }\nstruct C { d: list<string> = [\"a,tb\"] }",
    )
    .unwrap();
    let canonical = |name: &str| {
        let declaration = schema.find_declaration(name).unwrap();
        let typedef_schema_definition::TypeKind::Struct { fields, .. } = &declaration.kind else {
            panic!("`{name}` is a struct");
        };

        schema.resolve_default(&fields[0]).unwrap().to_canonical()
    };

    assert_ne!(canonical("A"), canonical("C"));
}
