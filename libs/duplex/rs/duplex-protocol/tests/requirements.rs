use duplex_protocol::{Definition, Protocol};
use typedef_schema::{Length, NumberKind, Range, StringEncoding, StringRequirements, TypeRef};

use crate::support::definition::ProtocolFixture;

#[test]
fn should_bound_utf16_le_using_the_largest_wire_size_for_a_utf8_limit() {
    let definition = ProtocolFixture::parse(
        "struct Text { utf8: string(..=64), utf16: string<utf16le>(..=64) }",
    );
    let fields = ProtocolFixture::find_struct_fields(&definition, "Text");

    assert_eq!(definition.compute_max_size(&fields[0].ty), Some(65));
    assert_eq!(definition.compute_max_size(&fields[1].ty), Some(129));
}

#[test]
fn should_read_the_requirements_of_each_type() {
    let source = "struct S { name: string(1..=32, match \"[a-z]+\"), age: u8(13..=120), score: f64(-0.5..=1.0), tags: list<string(..=16)>(..=8), avatar: bytes(..=256KiB), counts: record<u8>(1..), note: string(..=4)? }";

    let definition = ProtocolFixture::parse(source);

    let types: Vec<&TypeRef> = ProtocolFixture::find_struct_fields(&definition, "S")
        .iter()
        .map(|field| &field.ty)
        .collect();

    assert_eq!(
        types,
        [
            &TypeRef::String(
                StringEncoding::Utf8,
                StringRequirements {
                    length: Length {
                        min: 1,
                        max: Some(32)
                    },
                    pattern: Some("[a-z]+".to_owned()),
                }
            ),
            &TypeRef::Number(
                NumberKind::U8,
                Range {
                    min: Some("13".to_owned()),
                    max: Some("120".to_owned())
                }
            ),
            &TypeRef::Number(
                NumberKind::F64,
                Range {
                    min: Some("-0.5".to_owned()),
                    max: Some("1.0".to_owned())
                }
            ),
            &TypeRef::List(
                Box::new(TypeRef::String(
                    StringEncoding::Utf8,
                    StringRequirements {
                        length: Length {
                            min: 0,
                            max: Some(16)
                        },
                        pattern: None,
                    }
                )),
                Length {
                    min: 0,
                    max: Some(8)
                }
            ),
            &TypeRef::Bytes(Length {
                min: 0,
                max: Some(256 * 1024)
            }),
            &TypeRef::Record {
                key: Box::new(TypeRef::String(
                    StringEncoding::Utf8,
                    StringRequirements::default()
                )),
                value: Box::new(TypeRef::Number(NumberKind::U8, Range::default())),
                length: Length { min: 1, max: None },
            },
            &TypeRef::Nullable(Box::new(TypeRef::String(
                StringEncoding::Utf8,
                StringRequirements {
                    length: Length {
                        min: 0,
                        max: Some(4)
                    },
                    pattern: None,
                }
            ))),
        ]
    );
}

#[test]
fn should_read_limits_and_the_items_of_a_stream() {
    let source = ProtocolFixture::build_source(
        "limit 16KiB; provider D { message Upload { chunks: Stream<bytes(..=4KiB)>(..=1000) } -> bool timeout 5s limit 8KiB message Ping {} } client C {}",
        "",
    );

    let definition = ProtocolFixture::parse(&source);

    let protocol = ProtocolFixture::expect_protocol(&definition);
    let [upload, ping] = protocol.messages() else {
        unreachable!("two messages")
    };

    assert_eq!(protocol.limit, Some(16 * 1024));
    assert_eq!((upload.limit, upload.timeout), (Some(8 * 1024), Some(5000)));
    assert_eq!(
        upload
            .stream
            .as_ref()
            .expect("the upload message has a stream")
            .stream
            .items,
        Length {
            min: 0,
            max: Some(1000)
        }
    );
    assert_eq!(
        [protocol.limit_for(upload), protocol.limit_for(ping)],
        [8 * 1024, 16 * 1024]
    );
    assert_eq!(Protocol::DEFAULT_LIMIT, 64 * 1024);
}

#[test]
fn should_reject_a_range_that_isnt_one() {
    let types = [
        "string(1..4)",
        "string(..)",
        "u8(1...2)",
        "list<u8>(1KiB..)",
    ];

    let messages = types.map(|ty| {
        ProtocolFixture::expect_error_message(Definition::parse(&format!("struct S {{ a: {ty} }}")))
    });

    assert_eq!(
        messages,
        [
            "1:22: a range is `min..=max`, `..=max` or `min..`",
            "1:22: a range is `min..=max`, `..=max` or `min..`",
            "1:18: a range is `min..=max`, `..=max` or `min..`",
            "1:24: a count accepts no unit: `1KiB`",
        ]
    );
}

#[test]
fn should_reject_requirements_that_contradict_themselves() {
    let types = [
        "string(5..=4)",
        "u8(0..=300)",
        "i8(5..=-5)",
        "u32(0.5..)",
        "string(match \"(a\")",
    ];

    let messages = types.map(|ty| {
        ProtocolFixture::expect_error_message(Definition::parse(&format!("struct S {{ a: {ty} }}")))
    });

    assert_eq!(
        messages[0],
        "1:12: the length `5..=4` has a minimum greater than its maximum"
    );
    assert_eq!(
        messages[1],
        "1:12: invalid bounds for u8: the number is outside the range of u8 (bound `300`)"
    );
    assert_eq!(
        messages[2],
        "1:12: invalid bounds for i8: the minimum is greater than the maximum"
    );
    assert_eq!(
        messages[3],
        "1:12: invalid bounds for u32: expected an integer (bound `0.5`)"
    );
    assert!(
        messages[4].starts_with("1:12: invalid pattern `(a`: it is not a valid regular expression"),
        "{}",
        messages[4]
    );
}

#[test]
fn should_reject_defaults_and_constants_that_dont_meet_their_requirements() {
    let sources = [
        "struct S { a: string(..=2) = \"abc\" }",
        "struct S { a: string(match \"[a-z]+\") = \"A\" }",
        "struct S { a: u8(1..=5) = 9 }",
        "const NAME: string(1..) = \"\";",
    ];

    let messages =
        sources.map(|source| ProtocolFixture::expect_error_message(Definition::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: invalid default for `a`: the text is 3 bytes long, but the allowed length is ..=2",
            "1:12: invalid default for `a`: the text doesn't match the pattern `[a-z]+`",
            "1:12: invalid default for `a`: the value is outside the allowed range",
            "1:1: invalid value for the constant `NAME`: the text is 0 bytes long, but the allowed length is 1..",
        ]
    );
}

#[test]
fn should_reject_a_limit_on_what_the_client_sends_nothing_of() {
    let source =
        ProtocolFixture::build_source("provider D {} client C { message Shown {} limit 1KiB }", "");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(
        message,
        "1:59: `Shown` is a notification of the provider and cannot declare a `limit`; limits apply only to messages the client sends"
    );
}

#[test]
fn should_reject_bounded_fields_past_the_limit_of_their_frame() {
    let sources = [
        ProtocolFixture::build_source(
            "provider D { message Big { a: bytes(..=70KiB) } } client C {}",
            "",
        ),
        ProtocolFixture::build_source(
            "limit 1KiB; provider D { message Big { a: list<string(..=100)>(..=20) } } client C {}",
            "",
        ),
        ProtocolFixture::build_source(
            "provider D { message Up { chunks: Stream<bytes(..=2KiB)> } -> bool limit 1KiB } client C {}",
            "",
        ),
        ProtocolFixture::build_source(
            "provider D {} client C { message Get {} -> S limit 1KiB }",
            "struct S { a: string(..=2KiB), b: string }",
        ),
        ProtocolFixture::build_source(
            "limit 1KiB; provider D { message Big { a: record<Level, string(..=100)>(..=20) } } client C {}",
            "enum Level { Low, High }",
        ),
    ];

    let messages =
        sources.map(|source| ProtocolFixture::expect_error_message(Definition::parse(&source)));

    assert_eq!(
        messages,
        [
            "1:47: the message of `Big` has a maximum encoded size of 71683 bytes, more than its limit of 65536; increase the `limit` of `Big`",
            "1:59: the message of `Big` has a maximum encoded size of 2021 bytes, more than its limit of 1024; increase the `limit` of `Big`",
            "1:47: an item of the stream of `Up` has a maximum encoded size of 2050 bytes, more than its limit of 1024; increase the `limit` of `Up`",
            "1:59: the response of `Get` has a maximum encoded size of 2050 bytes, more than its limit of 1024; increase the `limit` of `Get`",
            "1:59: the message of `Big` has a maximum encoded size of 2041 bytes, more than its limit of 1024; increase the `limit` of `Big`",
        ]
    );
}

#[test]
fn should_accept_unbounded_fields_beside_bounded_ones_within_the_limit() {
    let source = ProtocolFixture::build_source(
        "limit 1KiB; provider D { message Note { title: string(..=100), body: string, tags: list<string> } } client C {}",
        "",
    );

    let result = Definition::parse(&source);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_include_wire_requirements_and_exclude_patterns_and_limits_from_the_fingerprint() {
    let plain = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "provider D { message Note { title: string, rating: u8, chunks: Stream<bytes> } -> bool } client C {}",
        "",
    ))
    .fingerprint();

    let non_wire_fingerprint = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "limit 4KiB; provider D { message Note { title: string(match \"[a-z]+\"), rating: u8, chunks: Stream<bytes>(..=10) } -> bool limit 2KiB } client C {}",
        "",
    ))
    .fingerprint();

    assert_eq!(non_wire_fingerprint, plain);

    let length_fingerprint = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "provider D { message Note { title: string(1..=100), rating: u8, chunks: Stream<bytes> } -> bool } client C {}",
        "",
    ))
    .fingerprint();

    assert_ne!(length_fingerprint, plain);

    let range_fingerprint = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "provider D { message Note { title: string, rating: u8(1..=5), chunks: Stream<bytes> } -> bool } client C {}",
        "",
    ))
    .fingerprint();

    assert_ne!(range_fingerprint, plain);
}
