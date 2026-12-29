use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use typecast_termbase_layout::{TermbaseLayout, TypeContent};
use typedef_schema::{AdditionTable, FillSource, Schema, Value, VersionHistory};
use typedef_test_support::{PanicMessage, SchemaFixture, TempRoot};

use crate::support::TermbaseFixture;

#[test]
fn should_reject_imported_declarations_with_the_other_schema_error() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema("level", &[("1.0", "struct Limit { v: u32 }")]);

    let schema = Schema::parse_in(
        "use level 1.0;\nstruct Local { limit: Limit }",
        &mut root.library(),
    )
    .expect("imported schema parses");
    let error = TermbaseLayout::new(&schema, &AdditionTable::EMPTY)
        .expect_err("imported declarations are unsupported");

    assert_eq!(
        error.to_string(),
        "termbase doesn't support the type `Limit` of another schema"
    );
}

#[test]
fn should_reject_optional_and_flattened_fields_before_checking_minor_defaults() {
    for (field, reason) in [
        ("inner?: Inner", "optional field `S.inner`"),
        ("flatten inner: Inner", "flattened field `S.inner`"),
        (
            "inner: Inner",
            "field `S.inner` of minor 1 without a default or a fill",
        ),
    ] {
        let schema = SchemaFixture::parse(&format!(
            "struct Inner {{ x: u32 }}\nstruct S {{ {field} }}"
        ));
        let mut additions = AdditionTable::default();

        additions.set_field(SchemaFixture::field(&schema, "S", "inner").id, 1);

        let error = TermbaseLayout::new(&schema, &additions).expect_err("invalid minor field");

        assert_eq!(
            error.to_string(),
            format!("termbase doesn't support the {reason}")
        );
    }
}

#[test]
fn should_accept_later_minor_fields_with_fill_or_default_and_expose_plan_fields() {
    let history = VersionHistory::<Schema>::load(
        &Path::new(env!("TYPEPORT_TESTS")).join("typecast/fixtures/minors"),
    )
    .expect("the minor fixture loads");
    let version = history.latest().expect("a version");
    let layout = TermbaseLayout::new(&version.definition, &version.additions)
        .expect("a minor with fills and defaults");
    let mut fields = layout.find_struct_fields("Note").fields();
    let heading = fields
        .find(|field| field.field.name == "heading")
        .expect("heading");
    let count = fields
        .find(|field| field.field.name == "count")
        .expect("count");

    assert_eq!(layout.schema(), &version.definition);
    assert_eq!(heading.since, 1);
    assert_eq!(
        heading.field.fill,
        Some(FillSource::Copy("title".to_owned()))
    );
    assert_eq!(heading.default, None);
    assert_eq!(count.since, 1);
    assert_eq!(count.default, Some(Value::Integer(3)));
}

#[test]
fn should_resolve_enumeration_values_union_variant_plans_and_type_names() {
    let schema = SchemaFixture::parse(
        "enum Sparse { Three = 3, Ten = 10, Eleven = 11 }\nunion U { Unit, Fields { a: u32, b: string } }\nstruct Empty {}",
    );
    let layout = TermbaseFixture::create_layout(&schema);

    assert_eq!(layout.types().len(), 3);
    assert!(layout.find_type("Missing").is_none());

    let sparse = layout.find_type("Sparse").expect("Sparse plan exists");
    let TypeContent::Enumeration(members) = &sparse.content else {
        panic!("an enumeration plan");
    };

    assert_eq!(sparse.name(), "Sparse");
    assert_eq!(
        members
            .iter()
            .map(|member| (member.member.name.as_str(), member.value))
            .collect::<Vec<_>>(),
        [("Three", 3), ("Ten", 10), ("Eleven", 11)]
    );

    let union = layout.find_type("U").expect("U plan exists");
    let TypeContent::Union(variants) = &union.content else {
        panic!("a union plan");
    };

    assert_eq!(variants.len(), 2);
    assert_eq!(variants[0].index, 0);
    assert!(variants[0].fields.is_empty());
    assert_eq!(variants[1].index, 1);
    assert_eq!(
        variants[1]
            .fields
            .fields()
            .map(|field| field.field.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(layout.find_struct_fields("Empty").is_empty());
}

#[test]
fn should_panic_in_find_struct_fields_for_missing_or_non_struct_types() {
    let schema = SchemaFixture::parse("union U { A }\nenum E { X }");
    let layout = TermbaseFixture::create_layout(&schema);

    for name in ["U", "E", "Absent"] {
        let panic = catch_unwind(AssertUnwindSafe(|| layout.find_struct_fields(name)))
            .expect_err("non-struct name panics");

        assert_eq!(
            PanicMessage::text(panic.as_ref()),
            format!("the schema has no struct `{name}`")
        );
    }
}
