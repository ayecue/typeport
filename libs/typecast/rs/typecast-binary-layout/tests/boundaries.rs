use std::panic::catch_unwind;

use typecast_binary_layout::{
    BinaryLayout, Bit, FieldValue, FlagWidth, PayloadPlan, Presence, TypeContent, TypePlan,
};
use typedef_schema::{
    AdditionTable, NumberKind, Schema, TypeShape, Value, Version, VersionHistory,
};
use typedef_test_support::{PanicMessage, SchemaFixture};

use crate::support::ADDITIONS;
use crate::support::plans::PlanSupport;

#[test]
fn should_accept_flag_widths_from_one_to_sixteen_and_reject_outside_bounds() {
    assert_eq!(FlagWidth::BYTE.bits(), 8);
    assert_eq!(FlagWidth::new(1).bits(), 1);
    assert_eq!(FlagWidth::new(16).bits(), 16);

    for bits in [0, 17, 255] {
        let panic = catch_unwind(|| FlagWidth::new(bits)).expect_err("out-of-range width panics");

        assert_eq!(
            PanicMessage::text(panic.as_ref()),
            "a flag unit carries 1 to 16 bits"
        );
    }
}

#[test]
fn should_pack_flags_into_units_of_an_arbitrary_bit_width() {
    let schema = SchemaFixture::parse("struct B { a?: bool, b?: bool }");
    let layout = BinaryLayout::with_flag_width(&schema, &ADDITIONS, 0, FlagWidth::new(3))
        .expect("revision 0 is supported");

    let fields = PlanSupport::struct_fields(&layout, "B");

    assert_eq!(fields.blocks[0].flags, [0b111, 0b1]);
    assert_eq!(
        fields.blocks[0].fields[1].value,
        FieldValue::Flag(Bit { unit: 1, mask: 1 })
    );
}

#[test]
fn should_distinguish_required_presence_from_omittable_fields_with_defaults() {
    let schema = SchemaFixture::parse(
        "struct S { a: bool, b?: bool, c: bool?, d?: bool?, e: u32, f?: u32, g: u32 = 7, h: string(1..) }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let fields = PlanSupport::struct_fields(&layout, "S");
    let plans: Vec<(bool, bool, bool)> = fields.blocks[0]
        .fields
        .iter()
        .map(|field| {
            (
                field.presence.is_required(),
                field.is_omittable(),
                field.default.is_some(),
            )
        })
        .collect();

    assert_eq!(
        plans,
        [
            (true, false, false),
            (false, true, false),
            (false, false, false),
            (false, true, false),
            (true, false, false),
            (false, true, false),
            (true, true, true),
            (true, false, false),
        ]
    );

    assert_eq!(fields.blocks[0].flags, [0xff, 1]);
    assert_eq!(
        fields.blocks[0].fields[3].presence.present,
        Some(Bit { unit: 0, mask: 32 })
    );
    assert_eq!(
        fields.blocks[0].fields[3].presence.non_null,
        Some(Bit { unit: 0, mask: 64 })
    );
    assert_eq!(
        fields.blocks[0].fields[3].value,
        FieldValue::Flag(Bit { unit: 0, mask: 128 })
    );
    assert_eq!(
        fields.blocks[0].fields[5].presence.present,
        Some(Bit { unit: 1, mask: 1 })
    );
    assert_eq!(fields.blocks[0].fields[6].default, Some(Value::Integer(7)));
    assert_eq!(fields.blocks[0].fields[7].default, None);

    let required = Presence::default();

    assert!(required.is_required());
}

#[test]
fn should_sort_fields_by_order_and_start_a_block_per_consecutive_minor_run() {
    let schema = SchemaFixture::parse("struct S { a: u32, b: u32, c: u32 }");
    let mut additions = AdditionTable::default();
    let a = SchemaFixture::field(&schema, "S", "a");
    let b = SchemaFixture::field(&schema, "S", "b");
    let c = SchemaFixture::field(&schema, "S", "c");

    additions.set_field(b.id, 1);

    let layout = BinaryLayout::new(&schema, &additions);
    let plan = layout.plan_fields(&[c, b, a]);

    assert!(!plan.is_empty());
    assert_eq!(
        plan.blocks
            .iter()
            .map(|block| block.since)
            .collect::<Vec<_>>(),
        [0, 1, 0]
    );

    let fields_in_order: Vec<(&str, usize)> = plan
        .fields()
        .map(|field| (field.field.name.as_str(), field.position))
        .collect();

    assert_eq!(fields_in_order, [("a", 0), ("b", 1), ("c", 2)]);

    let subset = layout.plan_fields(&[c, b]);
    let subset_fields: Vec<(&str, usize)> = subset
        .fields()
        .map(|field| (field.field.name.as_str(), field.position))
        .collect();

    assert_eq!(subset_fields, [("b", 0), ("c", 1)]);
    assert_eq!(
        subset
            .blocks
            .iter()
            .map(|block| (block.since, block.fields.len()))
            .collect::<Vec<_>>(),
        [(1, 1), (0, 1)]
    );
}

#[test]
fn should_report_an_empty_fields_plan_for_no_fields() {
    let schema = SchemaFixture::parse("struct Empty {}");
    let layout = BinaryLayout::new(&schema, &ADDITIONS);
    let fields = PlanSupport::struct_fields(&layout, "Empty");
    let planned = layout.plan_fields(&[]);

    assert!(fields.is_empty());
    assert_eq!(fields.blocks, []);
    assert!(planned.is_empty());

    assert_eq!(
        planned.properties(),
        Vec::<&typecast_binary_layout::FieldPlan<'_>>::new()
    );
    assert_eq!(planned.fields().count(), 0);
}

#[test]
fn should_expand_nested_flatten_fields_in_properties_while_keeping_inner_flag_units() {
    let schema = SchemaFixture::parse(
        "struct Leaf { x: bool }\nstruct Mid { a: u32, flatten leaf: Leaf, b?: string }\nstruct Outer { first: bool, flatten mid: Mid, last?: bool }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    let outer = PlanSupport::struct_fields(&layout, "Outer");

    assert_eq!(outer.fields().count(), 3);

    let properties: Vec<&str> = outer
        .properties()
        .iter()
        .map(|field| field.field.name.as_str())
        .collect();

    assert_eq!(properties, ["first", "a", "x", "b", "last"]);
    assert_eq!(outer.blocks[0].flags, [0b111]);

    let FieldValue::Flatten { name, fields: mid } = &outer.blocks[0].fields[1].value else {
        panic!("a flattened field");
    };

    assert_eq!(*name, "Mid");
    assert_eq!(mid.fields().count(), 3);
    assert!(outer.blocks[0].fields[1].presence.is_required());
    assert_eq!(mid.blocks[0].flags, [1]);

    let inner_positions: Vec<usize> = mid
        .properties()
        .iter()
        .map(|field| field.position)
        .collect();

    assert_eq!(inner_positions, [0, 0, 2]);
}

#[test]
fn should_find_types_by_name_and_plan_variant_payloads_and_member_values() {
    let schema = SchemaFixture::parse(
        "enum Color { Red = 2, Green = 5, Blue = 9 }\nunion U { Empty, Num(u32), Pair { x: u32, flag: bool } }",
    );
    let layout = BinaryLayout::new(&schema, &ADDITIONS);

    assert!(layout.find_type("Missing").is_none());
    assert_eq!(layout.find_type("U").map(TypePlan::name), Some("U"));

    let Some(TypeContent::Enumeration(members)) =
        layout.find_type("Color").map(|plan| &plan.content)
    else {
        panic!("an enumeration plan");
    };

    assert_eq!(
        members
            .iter()
            .map(|member| (member.member.name.as_str(), member.value, member.since))
            .collect::<Vec<_>>(),
        [("Red", 2, 0), ("Green", 5, 0), ("Blue", 9, 0)]
    );

    let Some(TypeContent::Union(variants)) = layout.find_type("U").map(|plan| &plan.content) else {
        panic!("a union plan");
    };

    assert_eq!(
        variants
            .iter()
            .map(|plan| (plan.variant.name.as_str(), plan.index, plan.since))
            .collect::<Vec<_>>(),
        [("Empty", 0, 0), ("Num", 1, 0), ("Pair", 2, 0)]
    );
    assert!(matches!(variants[0].payload, PayloadPlan::Unit));
    assert!(matches!(
        variants[1].payload,
        PayloadPlan::Value(TypeShape::Number(NumberKind::U32, _))
    ));

    let PayloadPlan::Fields(pair) = &variants[2].payload else {
        panic!("fields payload");
    };

    assert_eq!(
        pair.fields()
            .map(|field| field.field.name.as_str())
            .collect::<Vec<_>>(),
        ["x", "flag"]
    );
    assert_eq!(pair.blocks[0].flags, [1]);
}

#[test]
fn should_assign_since_minors_to_variants_and_enumeration_members_from_additions() {
    let versions = VersionHistory::<Schema>::from_sources(
        "additions",
        &[
            (Version::new(1, 0), "enum E { A }\nunion U { One }"),
            (
                Version::new(1, 1),
                "enum E { A, B }\nunion U { One, Two { v: u32 } }",
            ),
        ],
    )
    .expect("the versions build");
    let latest = versions.latest().expect("a latest version");
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);

    let Some(TypeContent::Enumeration(members)) = layout.find_type("E").map(|plan| &plan.content)
    else {
        panic!("an enumeration");
    };
    let Some(TypeContent::Union(variants)) = layout.find_type("U").map(|plan| &plan.content) else {
        panic!("a union");
    };

    assert_eq!(
        members
            .iter()
            .map(|member| member.since)
            .collect::<Vec<_>>(),
        [0, 1]
    );
    assert_eq!(
        variants
            .iter()
            .map(|variant| variant.since)
            .collect::<Vec<_>>(),
        [0, 1]
    );

    let PayloadPlan::Fields(two) = &variants[1].payload else {
        panic!("a fields payload");
    };

    assert_eq!(
        two.fields()
            .map(|field| field.field.name.as_str())
            .collect::<Vec<_>>(),
        ["v"]
    );
}

#[test]
fn should_track_utf16le_and_patterns_from_external_payloads() {
    let base_schema = SchemaFixture::parse("struct S { plain: string }");
    let initial = BinaryLayout::new(&base_schema, &ADDITIONS);

    assert!(!initial.uses_utf16_le());

    let no_patterns: &[&str] = &[];

    assert_eq!(initial.requirements().patterns(), no_patterns);

    let payloads = SchemaFixture::parse(
        r#"struct Payloads { text: string<utf16le>(match "[a-z]+"), pattern: string(match "[0-9]+"), map: record<string<utf16le>, string> }"#,
    );
    let utf16_ty = SchemaFixture::field_type(&payloads, "Payloads", "text");
    let pattern_ty = SchemaFixture::field_type(&payloads, "Payloads", "pattern");
    let record_ty = SchemaFixture::field_type(&payloads, "Payloads", "map");

    let mut patterns_only = BinaryLayout::new(&base_schema, &ADDITIONS);

    patterns_only.add_patterns_of(&pattern_ty);
    assert_eq!(patterns_only.requirements().patterns(), ["[0-9]+"]);
    assert!(!patterns_only.uses_utf16_le());

    let mut with_payload = BinaryLayout::new(&base_schema, &ADDITIONS);

    with_payload.add_payload(&utf16_ty);
    assert!(with_payload.uses_utf16_le());
    assert_eq!(with_payload.requirements().patterns(), ["[a-z]+"]);

    let mut with_record = BinaryLayout::new(&base_schema, &ADDITIONS);

    with_record.add_payload(&record_ty);
    assert!(with_record.uses_utf16_le());

    assert_eq!(with_record.requirements().patterns(), no_patterns);
}

#[test]
fn should_report_the_unsupported_revision_with_its_number_and_display_message() {
    let schema = SchemaFixture::parse("struct S {}");
    let error = BinaryLayout::at_revision(&schema, &ADDITIONS, u32::MAX)
        .expect_err("u32::MAX revision is unsupported");

    assert_eq!(error.revision, u32::MAX);
    assert_eq!(
        error.to_string(),
        "binary encoding revision 4294967295 is not supported; only revision 0 is available"
    );
}
