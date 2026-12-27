use typecast_cs::CsRequirementBuilder;
use typedef_cs::CsCode;
use typedef_schema::{
    Length, NumberKind, PatternTable, RequirementTable, StringRequirements, TypeShape,
};
use typedef_test_support::{EncodedPattern, SchemaFixture};

use crate::support::PatternSource;

#[test]
fn should_format_length_arguments_with_long_suffixes_and_max_value_sentinel() {
    assert_eq!(
        CsRequirementBuilder::create_length_arguments(Length::ANY),
        "0L, long.MaxValue"
    );
    assert_eq!(
        CsRequirementBuilder::create_length_arguments(Length {
            min: 0,
            max: Some(0),
        }),
        "0L, 0L"
    );
    assert_eq!(
        CsRequirementBuilder::create_length_arguments(Length {
            min: 3,
            max: Some(9),
        }),
        "3L, 9L"
    );
    assert_eq!(
        CsRequirementBuilder::create_length_arguments(Length {
            min: u32::MAX,
            max: Some(u32::MAX),
        }),
        "4294967295L, 4294967295L"
    );
}

#[test]
fn should_report_requirements_on_constrained_shapes_and_types_containing_them() {
    let schema = SchemaFixture::parse(
        r#"struct HasReq { s: string(1..=3) } struct NoReq { s: string } struct Holder { inner: HasReq, list: list<string(match "[0-9]")>, plain: list<u8> }"#,
    );
    let requirements = RequirementTable::new(&schema);
    let builder = CsRequirementBuilder::new(&requirements);

    assert!(builder.requires(&SchemaFixture::field_shape(&schema, "HasReq", "s")));
    assert!(!builder.requires(&SchemaFixture::field_shape(&schema, "NoReq", "s")));
    assert!(builder.requires(&SchemaFixture::field_shape(&schema, "Holder", "inner")));
    assert!(builder.requires(&SchemaFixture::field_shape(&schema, "Holder", "list")));
    assert!(!builder.requires(&SchemaFixture::field_shape(&schema, "Holder", "plain")));
    assert!(builder.requires(&TypeShape::Struct("HasReq")));
    assert!(!builder.requires(&TypeShape::Struct("NoReq")));
}

#[test]
fn should_format_string_arguments_with_pattern_reference_or_null() {
    let schema = SchemaFixture::parse(
        r#"struct S { plain: string(1..=5), matched: string(2.., match "[a-z]+"), any: string }"#,
    );
    let requirements = RequirementTable::new(&schema);
    let builder = CsRequirementBuilder::new(&requirements);

    let plain = SchemaFixture::field_shape(&schema, "S", "plain");
    let typedef_schema::TypeShape::String(_, plain_req) = plain else {
        panic!("a string");
    };

    assert_eq!(builder.create_string_arguments(plain_req), "1L, 5L, null");

    let typedef_schema::TypeShape::String(_, matched_req) =
        SchemaFixture::field_shape(&schema, "S", "matched")
    else {
        panic!("a string");
    };

    assert_eq!(
        builder.create_string_arguments(matched_req),
        "2L, long.MaxValue, Patterns.Pattern0"
    );

    let typedef_schema::TypeShape::String(_, any_req) =
        SchemaFixture::field_shape(&schema, "S", "any")
    else {
        panic!("a string");
    };

    assert_eq!(
        builder.create_string_arguments(any_req),
        "0L, long.MaxValue, null"
    );
}

#[test]
fn should_map_every_number_kind_to_its_range_type() {
    let expected = [
        (NumberKind::U8, "long"),
        (NumberKind::U16, "long"),
        (NumberKind::U32, "long"),
        (NumberKind::U64, "ulong"),
        (NumberKind::I8, "long"),
        (NumberKind::I16, "long"),
        (NumberKind::I32, "long"),
        (NumberKind::I64, "long"),
        (NumberKind::F32, "double"),
        (NumberKind::F64, "double"),
        (NumberKind::Fixed32, "long"),
        (NumberKind::Fixed64, "ulong"),
    ];

    for (kind, range) in expected {
        assert_eq!(
            CsRequirementBuilder::map_range_type(kind),
            range,
            "{kind:?}"
        );
    }
}

#[test]
fn should_resolve_numeric_bounds_with_typed_literals_casts_and_infinities() {
    let schema = SchemaFixture::parse(
        "struct N { u: u64(1..=100), p: u64(1..), i: i32(..=-5), b: u8(1..), f: f32(..=1.5), d: f64(0.5..), inf: f64(..=1e999), any: u32, s: string(1..=4), fixed: fixed64(5..) }",
    );

    for (field, kind, expected) in [
        (
            "u",
            NumberKind::U64,
            Some(("1ul".to_owned(), "100ul".to_owned())),
        ),
        (
            "p",
            NumberKind::U64,
            Some(("1ul".to_owned(), "(ulong)ulong.MaxValue".to_owned())),
        ),
        (
            "i",
            NumberKind::I32,
            Some(("(long)int.MinValue".to_owned(), "-5L".to_owned())),
        ),
        (
            "b",
            NumberKind::U8,
            Some(("1L".to_owned(), "(long)byte.MaxValue".to_owned())),
        ),
        (
            "f",
            NumberKind::F32,
            Some(("double.NegativeInfinity".to_owned(), "1.5".to_owned())),
        ),
        (
            "d",
            NumberKind::F64,
            Some(("0.5".to_owned(), "double.PositiveInfinity".to_owned())),
        ),
        (
            "inf",
            NumberKind::F64,
            Some((
                "double.NegativeInfinity".to_owned(),
                "double.PositiveInfinity".to_owned(),
            )),
        ),
        ("any", NumberKind::U32, None),
        ("s", NumberKind::U32, None),
        (
            "fixed",
            NumberKind::Fixed64,
            Some(("5ul".to_owned(), "(ulong)ulong.MaxValue".to_owned())),
        ),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "N", field);

        assert_eq!(
            CsRequirementBuilder::resolve_bounds(kind, &shape),
            expected,
            "{field}"
        );
    }
}

#[test]
fn should_write_no_patterns_when_the_schema_has_none() {
    let schema = SchemaFixture::parse("struct S { a: u32, b: string(1..=3) }");
    let requirements = RequirementTable::new(&schema);
    let builder = CsRequirementBuilder::new(&requirements);
    let mut code = CsCode::default();

    builder.generate_patterns(&mut code);

    assert_eq!(code.into_text(), "");
}

#[test]
fn should_encode_unicode_and_control_patterns_and_reuse_repeated_tables() {
    let schema = SchemaFixture::parse(EncodedPattern::SCHEMA);
    let requirements = RequirementTable::new(&schema);
    let builder = CsRequirementBuilder::new(&requirements);
    let mut code = CsCode::default();

    builder.generate_patterns(&mut code);
    EncodedPattern::assert_tables(
        requirements.patterns(),
        &PatternSource::extract_from_pattern_lines(&code.into_text()),
    );

    for (field, expected) in [
        ("accent", "4L, 6L, Patterns.Pattern0"),
        ("repeated", "2L, 6L, Patterns.Pattern0"),
        ("ascii", "0L, long.MaxValue, Patterns.Pattern5"),
        ("sequence", "0L, long.MaxValue, Patterns.Pattern9"),
    ] {
        let TypeShape::String(_, constraints) = SchemaFixture::field_shape(&schema, "S", field)
        else {
            panic!("expected a string field: {field}");
        };

        assert_eq!(builder.create_string_arguments(constraints), expected);
    }
}

#[test]
fn should_deduplicate_patterns_and_encode_the_dfa_table_layout_as_base64() {
    let schema = SchemaFixture::parse(
        r#"struct S { a: string(match "[a-z]+"), b: string(match "[0-9]{2,4}"), c: string(match "[a-z]+") }"#,
    );
    let requirements = RequirementTable::new(&schema);
    let builder = CsRequirementBuilder::new(&requirements);
    let patterns = requirements.patterns();

    assert_eq!(patterns.len(), 2);
    assert_eq!(
        builder.format_pattern_reference("[a-z]+"),
        "Patterns.Pattern0"
    );
    assert_eq!(
        builder.format_pattern_reference("[0-9]{2,4}"),
        "Patterns.Pattern1"
    );

    let mut code = CsCode::default();

    builder.generate_patterns(&mut code);

    let text = code.into_text();
    let encoded = PatternSource::extract_from_pattern_lines(&text);

    assert_eq!(encoded.len(), 2);
    assert!(text.starts_with("file static class Patterns\n{\n"));
    assert!(text.ends_with("}\n"));
    assert!(text.contains(
        "    public static readonly global::Typeport.Typedef.Core.Validation.Pattern Pattern0 = "
    ));
    assert!(text.contains(
        "    public static readonly global::Typeport.Typedef.Core.Validation.Pattern Pattern1 = "
    ));

    for (index, source) in patterns.iter().enumerate() {
        let table = PatternTable::compile(source).expect("the pattern compiles");

        EncodedPattern::assert_decodes_to_table(&encoded[index], &table);
    }

    let mut named = StringRequirements {
        length: Length::ANY,
        pattern: Some("[0-9]{2,4}".to_owned()),
    };

    assert_eq!(
        builder.create_string_arguments(&named),
        "0L, long.MaxValue, Patterns.Pattern1"
    );
    named.pattern = None;
    assert_eq!(
        builder.create_string_arguments(&named),
        "0L, long.MaxValue, null"
    );
}
