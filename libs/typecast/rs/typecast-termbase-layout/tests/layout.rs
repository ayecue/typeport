use typecast_termbase_layout::{TermbaseLayout, TypeContent};
use typedef_schema::{Schema, VersionHistory};
use typedef_test_support::{SchemaFixture, TempRoot};

use crate::support::{TermbaseFixture, UNIT_LIST};

#[test]
fn should_list_fields_in_recorded_order_and_mark_unit_lists() {
    let schema = SchemaFixture::parse(&format!(
        "{UNIT_LIST}enum Side {{ Top, Bottom }}\nstruct Point {{ x: i32, y: i32 }}\nstruct S {{ a: u8, b: i64, c: bool, d: Side, e: list<list<Point>>, f: string, @unit_list g: list<u16> }}"
    ));
    let layout = TermbaseFixture::create_layout(&schema);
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
fn should_reject_items_without_a_termbase_form() {
    for (ty, fragment) in [
        ("char", "the char of `S.a`"),
        ("list<char>", "the char of `S.a`"),
        ("bytes", "the bytes of `S.a`"),
        ("fixed32", "the number type of `S.a`; use integers or f64"),
        ("fixed64", "the number type of `S.a`; use integers or f64"),
        ("list<f32>", "the number type of `S.a`; use integers or f64"),
        ("record<string, u32>", "the record of `S.a`"),
        ("u32(1..)", "the requirements of `S.a`"),
        ("string(1..)", "the requirements of `S.a`"),
        ("bytes(2..)", "the requirements of `S.a`"),
    ] {
        assert_eq!(
            TermbaseFixture::find_error(&format!("struct S {{ a: {ty} }}")),
            format!("termbase doesn't support {fragment}"),
            "{ty}"
        );
    }

    assert_eq!(
        TermbaseFixture::find_error("union U { A { a: list<f32>? } }"),
        "termbase doesn't support the number type of `U.A.a`; use integers or f64"
    );
    assert_eq!(
        TermbaseFixture::find_error("union U { A(u32) }"),
        "termbase doesn't support the value of variant `U.A`; give it fields"
    );
}

#[test]
fn should_accept_nullable_fields() {
    let schema = SchemaFixture::parse(
        "struct Point { x: f64, y: f64 }\nstruct S { a: u32?, b: Point?, c: list<string?>, d: list<u64>? }",
    );

    let layout = TermbaseFixture::create_layout(&schema);

    assert_eq!(layout.find_struct_fields("S").fields().count(), 4);
}

#[test]
fn should_accept_unit_lists_of_unsigned_integers_only() {
    for ty in ["u8", "u16", "u32"] {
        let schema = SchemaFixture::parse(&format!(
            "{UNIT_LIST}struct S {{ @unit_list a: list<{ty}> }}"
        ));

        let layout = TermbaseFixture::create_layout(&schema);

        assert!(
            layout
                .find_struct_fields("S")
                .fields()
                .next()
                .unwrap()
                .is_unit_list,
            "{ty}"
        );
    }

    for ty in [
        "list<i32>",
        "list<u64>",
        "string",
        "u16",
        "list<u8>(1..)",
        "list<u8>(0..=10)",
        "list<u32(0..=10)>",
    ] {
        assert_eq!(
            TermbaseFixture::find_error(&format!("{UNIT_LIST}struct S {{ @unit_list a: {ty} }}")),
            "termbase doesn't support `@unit_list` on `S.a`, which isn't a list of u8, u16 or u32",
            "{ty}"
        );
    }
}

#[test]
fn should_give_fields_members_and_variants_the_minor_that_adds_them() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.record_schema(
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
    let history = VersionHistory::<Schema>::load(&folder).expect("the recorded schema loads");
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
