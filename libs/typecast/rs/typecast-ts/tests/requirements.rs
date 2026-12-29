use oxc_allocator::Allocator;
use typecast_ts::TsRequirementBuilder;
use typedef_schema::{Length, PatternTable, RequirementTable};
use typedef_test_support::{EncodedPattern, SchemaFixture};
use typedef_ts::{PATTERN_SYMBOL, Ts};

use crate::support::{PatternSource, TsRender};

#[test]
fn should_create_length_arguments_with_infinity_or_bounded_max() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let schema = SchemaFixture::parse("struct S { a: string }");
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    assert_eq!(
        TsRender::expressions(&ts, builder.create_length_arguments(Length::ANY)),
        ["0", "Infinity"]
    );
    assert_eq!(
        TsRender::expressions(
            &ts,
            builder.create_length_arguments(Length {
                min: 2,
                max: Some(7),
            }),
        ),
        ["2", "7"]
    );
    assert_eq!(
        TsRender::expressions(
            &ts,
            builder.create_length_arguments(Length {
                min: 0,
                max: Some(u32::MAX),
            }),
        ),
        ["0", "4294967295"]
    );
}

#[test]
fn should_qualify_global_infinity_and_number_when_names_are_reserved() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator).with_alias_prefix("Typeport");

    ts.reserve_name("Infinity");
    ts.reserve_name("Number");

    let schema = SchemaFixture::parse("struct S { a: f64(1.5..), b: string }");
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    assert_eq!(
        TsRender::expressions(&ts, builder.create_length_arguments(Length::ANY)),
        ["0", "globalThis.Infinity"]
    );

    let bounded = SchemaFixture::field_shape(&schema, "S", "a");

    assert_eq!(
        TsRender::expressions(
            &ts,
            builder
                .create_bound_arguments(&bounded)
                .expect("a bounded number"),
        ),
        ["1.5", "globalThis.Number.POSITIVE_INFINITY"]
    );
}

#[test]
fn should_create_string_arguments_with_or_without_the_pattern_constant() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let schema = SchemaFixture::parse(
        r#"struct S { plain: string(1..=5), matched: string(2.., match "[a-z]+"), bare: string(match "[0-9]") }"#,
    );
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    for (field, expected) in [
        ("plain", vec!["1".to_owned(), "5".to_owned()]),
        (
            "matched",
            vec![
                "2".to_owned(),
                "Infinity".to_owned(),
                "PATTERN_0".to_owned(),
            ],
        ),
        (
            "bare",
            vec![
                "0".to_owned(),
                "Infinity".to_owned(),
                "PATTERN_1".to_owned(),
            ],
        ),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);
        let typedef_schema::TypeShape::String(_, string_req) = shape else {
            panic!("a string shape");
        };

        assert_eq!(
            TsRender::expressions(&ts, builder.create_string_arguments(string_req)),
            expected,
            "{field}"
        );
    }
}

#[test]
fn should_allocate_collision_free_pattern_names_and_report_them_by_source() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);

    ts.reserve_name("PATTERN_0");
    ts.reserve_name("TypeportPATTERN_0");

    let schema =
        SchemaFixture::parse(r#"struct S { a: string(match "[a-z]+"), b: string(match "[0-9]") }"#);
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    assert_eq!(builder.find_pattern_name("[a-z]+"), "TypeportPATTERN_0_2");
    assert_eq!(builder.find_pattern_name("[0-9]"), "PATTERN_1");

    let statements = builder.generate_patterns();
    let text = ts.print(statements);

    assert!(text.contains("const TypeportPATTERN_0_2 = "), "{text}");
    assert!(text.contains("const PATTERN_1 = "), "{text}");
}

#[test]
fn should_create_exact_bigint_bounds_for_64_bit_integers_and_number_bounds_for_others() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let schema = SchemaFixture::parse(
        "struct S { i: i64(-9223372036854775808..=9223372036854775807), u: u64(0..=18446744073709551615), n: i32(-5..), f: f64(..=2.25), plain: i64, s: string(1..=3) }",
    );
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    for (field, expected) in [
        (
            "i",
            Some(vec![
                "-9223372036854775808n".to_owned(),
                "9223372036854775807n".to_owned(),
            ]),
        ),
        (
            "u",
            Some(vec!["0n".to_owned(), "18446744073709551615n".to_owned()]),
        ),
        ("n", Some(vec!["-5".to_owned(), "Infinity".to_owned()])),
        ("f", Some(vec!["-Infinity".to_owned(), "2.25".to_owned()])),
        ("plain", None),
        ("s", None),
    ] {
        let shape = SchemaFixture::field_shape(&schema, "S", field);
        let actual = builder
            .create_bound_arguments(&shape)
            .map(|arguments| TsRender::expressions(&ts, arguments));

        assert_eq!(actual, expected, "{field}");
    }
}

#[test]
fn should_encode_unicode_and_control_patterns_and_reuse_repeated_tables() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let schema = SchemaFixture::parse(EncodedPattern::SCHEMA);
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);
    let text = ts.print(builder.generate_patterns());

    EncodedPattern::assert_tables(
        requirements.patterns(),
        &PatternSource::extract_from_decode_calls(&text),
    );
    assert_eq!(ts.list_runtime_symbols(), [PATTERN_SYMBOL]);

    for (field, expected) in [
        ("accent", ["4", "6", "PATTERN_0"]),
        ("repeated", ["2", "6", "PATTERN_0"]),
        ("ascii", ["0", "Infinity", "PATTERN_5"]),
        ("sequence", ["0", "Infinity", "PATTERN_9"]),
    ] {
        let typedef_schema::TypeShape::String(_, constraints) =
            SchemaFixture::field_shape(&schema, "S", field)
        else {
            panic!("expected a string field: {field}");
        };

        assert_eq!(
            TsRender::expressions(&ts, builder.create_string_arguments(constraints)),
            expected,
        );
    }
}

#[test]
fn should_emit_pattern_decode_consts_and_register_only_used_runtime_symbols() {
    let allocator = Allocator::default();
    let ts = Ts::new(&allocator);
    let schema = SchemaFixture::parse(
        r#"struct S { a: string(match "[a-z]+"), b: string(match "[0-9]{2,4}") }"#,
    );
    let requirements = RequirementTable::new(&schema);
    let builder = TsRequirementBuilder::new(&ts, &requirements);

    assert_eq!(ts.list_runtime_symbols().len(), 0);

    let text = ts.print(builder.generate_patterns());
    let encoded = PatternSource::extract_from_decode_calls(&text);

    assert_eq!(encoded.len(), 2);
    for (index, source) in requirements.patterns().iter().enumerate() {
        let table = PatternTable::compile(source).expect("the pattern compiles");

        EncodedPattern::assert_decodes_to_table(&encoded[index], &table);
    }

    assert_eq!(
        text.matches("const ").count(),
        2,
        "one const per distinct pattern"
    );
    assert_eq!(ts.list_runtime_symbols(), [PATTERN_SYMBOL]);
}
