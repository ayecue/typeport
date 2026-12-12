use typecast_termbase_layout::{TermbaseLayout, TypeContent};
use typedef_schema::{AdditionTable, TypeKind};

use crate::support::{UNIT_LIST, create_layout, find_error, parse_schema, record_history};

#[test]
fn should_list_fields_in_recorded_order_and_mark_unit_lists() {
    let schema = parse_schema(&format!(
        "{UNIT_LIST}enum Side {{ Top, Bottom }}\nstruct Point {{ x: i32, y: i32 }}\nstruct S {{ a: u8, b: i64, c: bool, d: Side, e: list<list<Point>>, f: string, @unit_list g: list<u16> }}"
    ));
    let layout = create_layout(&schema).expect("a termbase schema");
    let fields: Vec<(&str, bool)> = layout
        .find_struct_fields("S")
        .fields()
        .map(|field| (field.field.name.as_str(), field.is_unit_list))
        .collect();

    assert_eq!(
        fields,
        [
            ("a", false),
            ("b", false),
            ("c", false),
            ("d", false),
            ("e", false),
            ("f", false),
            ("g", true)
        ]
    );
}

#[test]
fn should_give_unit_variants_no_fields() {
    let schema = parse_schema("union U { A, B { x: u32 } }");
    let layout = create_layout(&schema).expect("a termbase schema");
    let TypeContent::Union(variants) = &layout.types()[0].content else {
        panic!("a union");
    };

    assert!(variants[0].fields.is_empty());
    assert_eq!(variants[1].index, 1);
    assert!(!variants[1].fields.is_empty());
}

#[test]
fn should_reject_items_without_a_termbase_form() {
    assert_eq!(
        find_error("struct S { a?: u32 }"),
        "termbase doesn't support the optional field `S.a`"
    );
    assert_eq!(
        find_error("union U { A { a: list<f32>? } }"),
        "termbase doesn't support the number type of `U.A.a`; use integers or f64"
    );
    assert_eq!(
        find_error("struct S { a: list<f32> }"),
        "termbase doesn't support the number type of `S.a`; use integers or f64"
    );
    assert_eq!(
        find_error("struct S { a: u32(1..) }"),
        "termbase doesn't support the requirements of `S.a`"
    );
    assert_eq!(
        find_error("union U { A(u32) }"),
        "termbase doesn't support the value of variant `U.A`; give it fields"
    );
    assert_eq!(
        find_error("struct S { a: record<string, u32> }"),
        "termbase doesn't support the record of `S.a`"
    );
}

#[test]
fn should_accept_nullable_fields() {
    let schema = parse_schema(
        "struct Point { x: i32, y: i32 }\nstruct S { a: u32?, b: Point?, c: list<string?> }",
    );

    assert!(create_layout(&schema).is_ok());
}

#[test]
fn should_accept_unit_lists_of_unsigned_integers_only() {
    for ty in ["u8", "u16", "u32"] {
        let schema = parse_schema(&format!(
            "{UNIT_LIST}struct S {{ @unit_list a: list<{ty}> }}"
        ));

        assert!(create_layout(&schema).is_ok(), "{ty}");
    }

    for ty in ["list<i32>", "list<u64>", "string", "u16"] {
        assert_eq!(
            find_error(&format!("{UNIT_LIST}struct S {{ @unit_list a: {ty} }}")),
            "termbase doesn't support `@unit_list` on `S.a`, which isn't a list of u8, u16 or u32",
            "{ty}"
        );
    }
}

#[test]
fn should_give_fields_members_and_variants_the_minor_that_adds_them() {
    let history = record_history(
        "minor_items",
        &[
            (
                "1.0",
                "enum Side { Top }\nstruct S { a: u32 }\nunion U { A { a: u32 } }",
            ),
            (
                "1.1",
                "enum Side { Top, Left }\nstruct S { a: u32, b: u32 = 2 }\nunion U { A { a: u32, b: Side = Top }, B }",
            ),
        ],
    );
    let version = history.latest().expect("a version");
    let layout =
        TermbaseLayout::new(&version.definition, &version.additions).expect("a termbase schema");
    let fields: Vec<(&str, u16)> = layout
        .find_struct_fields("S")
        .fields()
        .map(|field| (field.field.name.as_str(), field.since))
        .collect();
    let Some(TypeContent::Enumeration(members)) =
        layout.find_type("Side").map(|plan| &plan.content)
    else {
        panic!("an enumeration");
    };
    let Some(TypeContent::Union(variants)) = layout.find_type("U").map(|plan| &plan.content) else {
        panic!("a union");
    };
    let variant_fields: Vec<(&str, u16)> = variants[0]
        .fields
        .fields()
        .map(|field| (field.field.name.as_str(), field.since))
        .collect();

    assert_eq!(fields, [("a", 0), ("b", 1)]);
    assert_eq!(variant_fields, [("a", 0), ("b", 1)]);
    assert_eq!(
        members
            .iter()
            .map(|member| (member.member.name.as_str(), member.since))
            .collect::<Vec<_>>(),
        [("Top", 0), ("Left", 1)]
    );
    assert_eq!(
        variants
            .iter()
            .map(|variant| (variant.variant.name.as_str(), variant.since))
            .collect::<Vec<_>>(),
        [("A", 0), ("B", 1)]
    );
}

#[test]
fn should_require_a_default_or_a_fill_for_a_field_of_a_later_minor() {
    let schema = parse_schema("struct S { a: u32, b: u32 }\nstruct T { a: u32, b: u32 = 1 }");
    let mut additions = AdditionTable::default();

    for name in ["S", "T"] {
        let Some(TypeKind::Struct { fields, .. }) = schema
            .find_declaration(name)
            .map(|declaration| &declaration.kind)
        else {
            panic!("a struct");
        };

        additions.set_field(fields[1].id, 1);
    }

    let error = TermbaseLayout::new(&schema, &additions)
        .expect_err("`S.b` has no default")
        .to_string();

    assert_eq!(
        error,
        "termbase doesn't support the field `S.b` of minor 1 without a default or a fill"
    );
}
