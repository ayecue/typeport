use typecast_binary_layout::{
    BinaryLayout, BitField, FieldValue, FlagWidth, IntEncoding, LengthEncoding, ListEncoding,
    PayloadPlan, Presence, TagWidth, TagWidthTransition, TypeContent,
};
use typedef_schema::{
    AdditionTable, Length, NumberKind, Range, Schema, StringEncoding, StringRequirements,
    TypeShape, Version, VersionHistory,
};

use crate::support::{create_bit, create_layout, find_struct_fields_plan, parse_schema};

#[test]
fn should_reject_unsupported_encoding_revisions_including_zero() {
    let schema = Schema::default();
    let error0 = BinaryLayout::at_revision(&schema, &AdditionTable::default(), 0)
        .expect_err("revision 0 is incompatible");

    assert_eq!(error0.revision, 0);

    let error2 = BinaryLayout::at_revision(&schema, &AdditionTable::default(), 2)
        .expect_err("revision 2 is unsupported");

    assert_eq!(error2.revision, 2);
}

#[test]
fn should_keep_2bit_pairs_within_the_same_byte_and_continue_into_next_byte() {
    let schema = parse_schema(
        "struct S { a: bool, b: bool, c: bool, d: bool, e: bool, f: bool, g: bool, h: bool?, i: u8 }",
    );
    let layout = create_layout(&schema);
    let fields = find_struct_fields_plan(&layout, 0);

    // 7 bools take bits 0..7 in byte 0; `h: bool?` is a 2-bit pair so it aligns to byte 1.
    assert_eq!(
        fields.blocks[0].fields[7].presence,
        Presence::Nullable(create_bit(1, 0b01))
    );
    assert_eq!(
        fields.blocks[0].fields[7].value,
        FieldValue::Flag(create_bit(1, 0b10))
    );
    assert_eq!(fields.blocks[0].flags, [0x7f, 0b11]);
    assert_eq!(fields.blocks[0].canonical_pairs, [0, 0b01]);
}

#[test]
fn should_pack_the_flags_into_units_of_the_flag_width() {
    let schema = parse_schema(
        "struct S { a: bool, b: bool, c: bool, d: bool, e: bool, f: bool, g: bool, h: bool?, i: bool, j: bool, k: bool, l: bool, m: bool, n: bool, o: bool, p: bool }",
    );
    let additions = AdditionTable::default();
    let layout = BinaryLayout::with_flag_width(&schema, &additions, 1, FlagWidth::new(15))
        .expect("revision 1 is supported");

    let fields = find_struct_fields_plan(&layout, 0);

    assert_eq!(
        fields.blocks[0].fields[7].value,
        FieldValue::Flag(create_bit(0, 0x100))
    );
    assert_eq!(
        fields.blocks[0].fields[14].value,
        FieldValue::Flag(create_bit(1, 1))
    );
    assert_eq!(fields.blocks[0].flags, [0x7fff, 0b11]);
    assert_eq!(layout.flag_width(), FlagWidth::new(15));
}

#[test]
fn should_lay_out_no_flags_without_booleans_or_presences() {
    let schema = parse_schema("struct S { a: string, b: list<bool> }");
    let layout = create_layout(&schema);

    assert_eq!(
        find_struct_fields_plan(&layout, 0).blocks[0].flags,
        Vec::<u16>::new()
    );
}

#[test]
fn should_resolve_declared_types_and_tag_widths() {
    let schema = parse_schema(
        "struct S { u: U, e: list<E?>, s: record<S> }\nunion U { A, B(E) }\nenum E { X }",
    );
    let layout = create_layout(&schema);

    let tys: Vec<_> = find_struct_fields_plan(&layout, 0)
        .fields()
        .map(|field| field.ty.clone())
        .collect();

    assert_eq!(
        tys,
        [
            TypeShape::Union("U"),
            TypeShape::List(
                Box::new(TypeShape::Nullable(Box::new(TypeShape::Enumeration("E")))),
                Length::ANY
            ),
            TypeShape::Record {
                key: Box::new(TypeShape::String(
                    StringEncoding::Utf8,
                    &StringRequirements::default()
                )),
                value: Box::new(TypeShape::Struct("S")),
                length: Length::ANY,
            },
        ]
    );

    let TypeContent::Union(union_plan) = &layout.types()[1].content else {
        panic!("a union");
    };

    assert_eq!(union_plan.tag.constant_width(), Some(TagWidth::U8));
    assert_eq!(
        union_plan
            .variants
            .iter()
            .map(|variant| (variant.index, variant.payload.clone()))
            .collect::<Vec<_>>(),
        [
            (0, PayloadPlan::Unit),
            (1, PayloadPlan::Value(TypeShape::Enumeration("E")))
        ]
    );

    let TypeContent::Enumeration(enum_plan) = &layout.types()[2].content else {
        panic!("an enum");
    };

    assert_eq!(enum_plan.tag.constant_width(), Some(TagWidth::Zero));
}

#[test]
fn should_merge_local_flattened_structs_into_enclosing_block() {
    let schema = parse_schema(
        "struct Outer { first: bool, flatten inner: Inner, last: bool }\nstruct Inner { flag: bool, text: string }",
    );
    let layout = create_layout(&schema);

    let outer = find_struct_fields_plan(&layout, 0);

    // All 3 bools share one single flag byte!
    assert_eq!(outer.blocks[0].flags, [0b111]);

    let properties: Vec<&str> = outer
        .properties()
        .iter()
        .map(|field| field.field.name.as_str())
        .collect();

    assert_eq!(properties, ["first", "flag", "text", "last"]);
    assert_eq!(outer.blocks[0].fields[1].flatten_path.len(), 1);
    assert_eq!(
        outer.blocks[0].fields[1].flatten_path[0].field_name,
        "inner"
    );
    assert_eq!(outer.blocks[0].fields[1].validation_path(), [1, 0]);
}

#[test]
fn should_assign_dense_ordinals_while_preserving_explicit_member_values() {
    let schema = parse_schema("enum E { A, B }\nenum F { A = 7, B = 3 }");
    let layout = create_layout(&schema);

    let plans: Vec<Vec<(u32, u32)>> = layout
        .types()
        .iter()
        .map(|plan| match &plan.content {
            TypeContent::Enumeration(enumeration) => enumeration
                .members
                .iter()
                .map(|member| (member.ordinal, member.value))
                .collect(),
            _ => panic!("an enumeration"),
        })
        .collect();

    assert_eq!(plans, [vec![(0, 0), (1, 1)], vec![(0, 7), (1, 3)]]);
}

#[test]
fn should_put_the_fields_of_each_minor_in_their_own_block() {
    let versions = VersionHistory::<Schema>::from_sources(
        "test",
        &[
            (Version::new(1, 0), "struct S { a: bool, b: u8 }"),
            (Version::new(1, 1), "struct S { a: bool, b: u8, c?: bool }"),
        ],
    )
    .expect("the test versions are accepted");
    let latest = versions.latest().expect("a latest version");

    let layout = BinaryLayout::new(&latest.definition, &latest.additions);

    let blocks: Vec<(u16, usize, Vec<u16>, usize)> = find_struct_fields_plan(&layout, 0)
        .blocks
        .iter()
        .map(|block| {
            (
                block.since,
                block.fields.len(),
                block.flags.clone(),
                block.fixed_bytes,
            )
        })
        .collect();

    assert_eq!(blocks, [(0, 2, vec![1], 1), (1, 1, vec![0b11], 0)]);
}

#[test]
fn should_plan_sub_byte_packed_ints_fixed_prefixes_and_requirements() {
    let schema = parse_schema(
        "enum HttpStatus { Ok = 200, NotFound = 404, Error = 500 }\n\
         struct Options { verbose: bool, retries: u8(0..=3) }\n\
         struct Session {\n\
             name: string(1..=32),\n\
             port: u32(1024..=65535),\n\
             status: HttpStatus,\n\
             rating: u8(0..=5),\n\
             sha: bytes(4..=4),\n\
             flags: list<bool>,\n\
             flatten opts: Options,\n\
             timeout?: u32(100..=300),\n\
         }",
    );
    let layout = create_layout(&schema);
    let session = find_struct_fields_plan(&layout, 2);
    let block = &session.blocks[0];

    // Header: rating (3b) + opts.verbose (1b) + opts.retries (2b) + timeout present (1b) = 7 bits -> 0x7f
    assert_eq!(block.flags, [0x7f]);
    assert_eq!(
        block.fields[3].value,
        FieldValue::PackedInt {
            kind: NumberKind::U8,
            bits: BitField {
                unit: 0,
                shift: 0,
                width: 3
            },
            min: 0,
            span: 5,
        }
    );
    // Fixed prefix: port (2B) + status (1B) + sha (4B) = 7 bytes
    assert_eq!(block.fixed_bytes, 7);
    assert_eq!(
        block
            .fixed_fields
            .iter()
            .map(|f| (block.fields[f.index].field.name.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [("port", 0, 2), ("status", 2, 1), ("sha", 3, 4)]
    );
    // Tail: name, flags, timeout
    assert_eq!(
        block
            .tail_fields
            .iter()
            .map(|&idx| block.fields[idx].field.name.as_str())
            .collect::<Vec<_>>(),
        ["name", "flags", "timeout"]
    );
}

#[test]
fn should_resolve_int_length_list_and_tag_encodings() {
    assert_eq!(
        IntEncoding::resolve(
            NumberKind::U32,
            &Range {
                min: Some("2".into()),
                max: Some("2".into()),
            }
        ),
        IntEncoding::Constant(2)
    );
    assert_eq!(
        IntEncoding::resolve(
            NumberKind::I32,
            &Range {
                min: Some("-40".into()),
                max: Some("85".into()),
            }
        ),
        IntEncoding::FixedU8 { min: -40 }
    );
    assert_eq!(
        IntEncoding::resolve(
            NumberKind::U32,
            &Range {
                min: Some("1024".into()),
                max: Some("65535".into()),
            }
        ),
        IntEncoding::FixedU16 { min: 1024 }
    );
    assert_eq!(
        IntEncoding::resolve(
            NumberKind::I32,
            &Range {
                min: Some("0".into()),
                max: None,
            }
        ),
        IntEncoding::UnsignedVarint { min: 0 }
    );
    assert_eq!(
        IntEncoding::resolve(
            NumberKind::I32,
            &Range {
                min: None,
                max: Some("0".into()),
            }
        ),
        IntEncoding::NegatedVarint { max: 0 }
    );
    assert_eq!(
        LengthEncoding::resolve(Length {
            min: 32,
            max: Some(32)
        }),
        LengthEncoding::Exact(32)
    );
    assert_eq!(
        LengthEncoding::resolve(Length {
            min: 1,
            max: Some(256)
        }),
        LengthEncoding::FixedU8 { min: 1 }
    );
    assert_eq!(
        LengthEncoding::resolve(Length {
            min: 128,
            max: Some(65_663)
        }),
        LengthEncoding::FixedU16 { min: 128 }
    );
    assert_eq!(
        LengthEncoding::resolve_utf16_le(Length {
            min: 4,
            max: Some(4)
        }),
        LengthEncoding::FixedU8 { min: 0 }
    );
    assert_eq!(
        ListEncoding::resolve(&TypeShape::Bool),
        ListEncoding::PackedBool
    );
    assert_eq!(
        ListEncoding::resolve(&TypeShape::Nullable(Box::new(TypeShape::Bool))),
        ListEncoding::PackedNullableBool
    );
    assert_eq!(
        ListEncoding::resolve(&TypeShape::Nullable(Box::new(TypeShape::Char))),
        ListEncoding::PresenceBitset
    );

    let versions = VersionHistory::<Schema>::from_sources(
        "tags",
        &[
            (Version::new(1, 0), "union U { A }"),
            (Version::new(1, 1), "union U { A, B }"),
        ],
    )
    .unwrap();
    let latest = versions.latest().unwrap();
    let layout = BinaryLayout::new(&latest.definition, &latest.additions);
    let TypeContent::Union(u) = &layout.types()[0].content else {
        panic!("union");
    };

    assert_eq!(u.tag.constant_width(), None);
    assert_eq!(
        u.tag.widths,
        [
            TagWidthTransition {
                since: 0,
                width: TagWidth::Zero
            },
            TagWidthTransition {
                since: 1,
                width: TagWidth::U8
            },
        ]
    );
}
