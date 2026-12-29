use duplex_protocol::{
    Definition, HealthCheckSetting, Response, ResponseBody, Role, Security, SecurityLevel, Status,
    Stream,
};
use typedef_schema::{
    Length, Literal, NumberKind, Payload, Range, StringEncoding, StringRequirements, TypeKind,
    TypeRef, Value, Version,
};

use crate::support::definition::{ProtocolFixture, SHOP};

#[test]
fn should_number_the_messages_each_peer_handles_in_their_order() {
    let source = SHOP;

    let definition = ProtocolFixture::parse(source);

    let messages: Vec<(&str, u32, Role)> = ProtocolFixture::expect_protocol(&definition)
        .messages()
        .iter()
        .map(|message| (message.name.as_str(), message.id, message.receiver))
        .collect();

    assert_eq!(
        messages,
        [
            ("Order", 0, Role::Provider),
            ("Cancel", 1, Role::Provider),
            ("Confirm", 0, Role::Client),
        ]
    );
}

#[test]
fn should_find_the_peers_by_their_role() {
    let definition = ProtocolFixture::parse(SHOP);
    let protocol = ProtocolFixture::expect_protocol(&definition);

    let peers = [Role::Client, Role::Provider].map(|role| protocol.find_peer(role).name.as_str());

    assert_eq!(peers, ["Customer", "Counter"]);
}

#[test]
fn should_read_the_channel_of_a_protocol() {
    let source = SHOP;

    let definition = ProtocolFixture::parse(source);

    assert_eq!(
        ProtocolFixture::expect_protocol(&definition).channel,
        "shop"
    );
}

#[test]
fn should_read_fields_with_their_modifiers() {
    let source = SHOP;

    let definition = ProtocolFixture::parse(source);

    let messages = ProtocolFixture::expect_protocol(&definition).messages();
    let order = &messages[0];
    let fields: Vec<(&str, bool, &TypeRef)> = order
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.optional, &field.ty))
        .collect();

    assert_eq!(
        fields,
        [
            (
                "item",
                false,
                &TypeRef::String(StringEncoding::Utf8, StringRequirements::default())
            ),
            (
                "count",
                false,
                &TypeRef::Number(NumberKind::U32, Range::default())
            ),
            ("gift", true, &TypeRef::Bool),
            (
                "note",
                false,
                &TypeRef::Nullable(Box::new(TypeRef::String(
                    StringEncoding::Utf8,
                    StringRequirements::default()
                )))
            ),
        ]
    );
    assert_eq!(
        order.response,
        Some(Response {
            body: ResponseBody::Value(TypeRef::Declaration("Receipt".to_owned())),
            failure: Some(TypeRef::Declaration("OutOfStock".to_owned())),
        })
    );
    assert!(messages[2].fields[0].flatten);
}

#[test]
fn should_read_the_payloads_of_variants() {
    let source = SHOP;

    let definition = ProtocolFixture::parse(source);

    let TypeKind::Union(variants) = &definition
        .schema()
        .find_declaration("Receipt")
        .expect("the definition declares `Receipt`")
        .kind
    else {
        panic!("a union");
    };

    assert!(matches!(&variants[0].payload, Payload::Fields(fields) if fields.len() == 2));
    assert_eq!(
        variants[1].payload,
        Payload::Value(TypeRef::String(
            StringEncoding::Utf8,
            StringRequirements::default()
        ))
    );
    assert_eq!(variants[2].payload, Payload::Unit);
}

#[test]
fn should_read_doc_comments_and_drop_other_comments() {
    let source =
        "// A note.\n/// The first line.\n///\n///  Indented.\n//// Not a doc.\nenum E { A }";

    let definition = ProtocolFixture::parse(source);

    assert_eq!(
        definition.schema().types()[0].docs.lines(),
        ["The first line.", "", " Indented."]
    );
}

#[test]
fn should_allow_a_definition_of_types_only() {
    let source = "struct Point { x: f64, y: f64 }";

    let definition = ProtocolFixture::parse(source);

    assert!(definition.protocol().is_none());
    assert_eq!(definition.schema().types().len(), 1);
}

#[test]
fn should_take_flatten_as_a_field_name_without_a_following_name() {
    let source = "struct S { flatten: bool }";

    let definition = ProtocolFixture::parse(source);

    let fields = ProtocolFixture::find_struct_fields(&definition, "S");

    assert_eq!(fields[0].name, "flatten");
    assert!(!fields[0].flatten);
}

#[test]
fn should_tell_where_the_syntax_breaks() {
    let source = "struct S {\n  a: string\n  b: bool\n}";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "3:3: expected `}`, found `b`");
}

#[test]
fn should_require_a_client_and_a_provider() {
    let source = ProtocolFixture::build_source("client C {}", "");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(
        message,
        "1:15: the protocol needs both a client and a provider"
    );
}

#[test]
fn should_reject_a_second_peer_of_a_role() {
    let source = ProtocolFixture::build_source("client C {} client D {}", "");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(message, "1:46: the protocol has more than one client");
}

#[test]
fn should_read_what_a_response_fails_with() {
    let source = SHOP;

    let definition = ProtocolFixture::parse(source);

    let failures: Vec<_> = ProtocolFixture::expect_protocol(&definition)
        .messages()
        .iter()
        .map(|message| message.failure())
        .collect();

    assert_eq!(
        failures,
        [
            Some(&TypeRef::Declaration("OutOfStock".to_owned())),
            None,
            None
        ]
    );
}

#[test]
fn should_read_a_message_without_a_response_as_a_notification() {
    let source = ProtocolFixture::build_source("client C { message N {} } provider D {}", "");

    let definition = ProtocolFixture::parse(&source);

    assert_eq!(
        ProtocolFixture::expect_protocol(&definition).messages()[0].response,
        None
    );
}

#[test]
fn should_read_streamed_responses() {
    let parse_response = |response_source: &str| {
        let source = ProtocolFixture::build_source(
            &format!("client C {{ message R {{}} -> {response_source} }} provider D {{}}"),
            "struct S {}\nstruct E {}\nenum F { A }",
        );

        ProtocolFixture::expect_protocol(&ProtocolFixture::parse(&source)).messages()[0]
            .response
            .clone()
            .expect("the test message has a response")
    };
    let create_declaration = |name: &str| Some(TypeRef::Declaration(name.to_owned()));
    let create_stream_body = |start, end| {
        ResponseBody::Stream(Stream {
            start,
            end,
            item: TypeRef::Number(NumberKind::U8, Range::default()),
            items: Length::ANY,
        })
    };
    let responses = [
        "Stream<u8>",
        "Stream(S, E)<u8>",
        "Stream(_, E)<u8>",
        "Result<Stream(S, _)<u8>, F>",
    ];

    let streams = responses.map(parse_response);

    assert_eq!(
        streams.map(|response| (response.body, response.failure)),
        [
            (create_stream_body(None, None), None),
            (
                create_stream_body(create_declaration("S"), create_declaration("E")),
                None
            ),
            (create_stream_body(None, create_declaration("E")), None),
            (
                create_stream_body(create_declaration("S"), None),
                create_declaration("F")
            ),
        ]
    );
}

#[test]
fn should_read_the_stream_of_a_message() {
    let source = ProtocolFixture::build_source(
        "provider D { message Upload { name: string, chunks: Stream(_, u32)<bytes> } -> bool } client C {}",
        "",
    );

    let definition = ProtocolFixture::parse(&source);

    let upload = &ProtocolFixture::expect_protocol(&definition).messages()[0];

    assert_eq!(upload.fields.len(), 1);

    let stream = upload
        .stream
        .as_ref()
        .expect("the upload message has a stream");

    assert_eq!(stream.name, "chunks");
    assert_eq!(
        stream.stream,
        Stream {
            start: None,
            end: Some(TypeRef::Number(NumberKind::U32, Range::default())),
            item: TypeRef::Bytes(Length::ANY),
            items: Length::ANY,
        }
    );
}

#[test]
fn should_reject_streams_out_of_place() {
    let messages = [
        "message R { items: Stream<u8>, name: string } -> u8",
        "message R { items: Stream(u8, _)<u8> } -> u8",
        "message R { items: Stream<u8> }",
        "message R { items?: Stream<u8> } -> u8",
    ];

    let errors = messages.map(|message| {
        ProtocolFixture::expect_error_message(Definition::parse(&ProtocolFixture::build_source(
            &format!("client C {{ {message} }} provider D {{}}"),
            "",
        )))
    });

    assert_eq!(
        errors,
        [
            "1:76: a stream must be the message's last field",
            "1:64: a message's stream can't declare a start value; the message's other fields serve as its start",
            "1:45: `R` has a stream, so it must declare a response: the result its receiver reports",
            "1:57: a stream can't be optional or flattened",
        ]
    );
}

#[test]
fn should_reject_a_type_named_as_a_keyword_of_responses() {
    let source = "use core 1.0;\nstruct Stream {}";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "2:1: the name `Stream` is reserved as a keyword of responses"
    );
}

#[test]
fn should_read_the_values_given_to_members() {
    let source = "enum Code { Closed = 1, Timeout = 2 }";

    let definition = ProtocolFixture::parse(source);

    let TypeKind::Enumeration(members) = &definition.schema().types()[0].kind else {
        panic!("an enumeration");
    };
    let values: Vec<_> = members
        .iter()
        .map(|member| (member.name.as_str(), member.value))
        .collect();

    assert_eq!(values, [("Closed", Some(1)), ("Timeout", Some(2))]);
}

#[test]
fn should_read_bytes_and_fixed_width_integers() {
    let source = "struct S { data: bytes, hash: fixed32, seed: fixed64 }";

    let definition = ProtocolFixture::parse(source);

    let tys: Vec<_> = ProtocolFixture::find_struct_fields(&definition, "S")
        .iter()
        .map(|field| &field.ty)
        .collect();

    assert_eq!(
        tys,
        [
            &TypeRef::Bytes(Length::ANY),
            &TypeRef::Number(NumberKind::Fixed32, Range::default()),
            &TypeRef::Number(NumberKind::Fixed64, Range::default()),
        ]
    );
}

#[test]
fn should_reject_a_value_past_u32() {
    let source = "enum E { A = 4294967296 }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:14: `4294967296` is too large; the maximum is 4,294,967,295"
    );
}

#[test]
fn should_read_the_core_and_the_statuses_of_versions() {
    let source = "use core 1.2;\ndeprecated 1.0 \"use 2.0\";\nunsupported 1.1;\nprotocol P = \"p\" { client C {} provider D {} }";

    let definition = ProtocolFixture::parse(source);

    assert_eq!(definition.core(), Some(Version::new(1, 2)));
    assert_eq!(*definition.status(), Status::Current);
    assert_eq!(
        definition.version_statuses(),
        [
            (
                Version::new(1, 0),
                Status::Deprecation("use 2.0".to_owned())
            ),
            (Version::new(1, 1), Status::Unavailable),
        ]
    );
}

#[test]
fn should_reject_an_import_without_a_schema_library() {
    let source = "use documents 1.0 as docs;\nstruct S {}";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:1: no schema folder `documents` in an empty schema library"
    );
}

#[test]
fn should_require_a_protocol_to_use_the_core() {
    let source = "protocol P = \"p\" { client C {} provider D {} }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:1: a protocol must declare the core version it builds on, such as `use core 1.0;`"
    );
}

#[test]
fn should_read_the_handshake_s_payloads() {
    let source = ProtocolFixture::build_source(
        "open Credentials; ack Session; refuse Denial; client C {} provider D {}",
        "struct Credentials { token: string }\nstruct Session { user: string }\nenum Denial { Expired }",
    );

    let definition = ProtocolFixture::parse(&source);

    let handshake = &ProtocolFixture::expect_protocol(&definition).handshake;

    assert_eq!(
        [&handshake.open, &handshake.ack, &handshake.refusal].map(Clone::clone),
        ["Credentials", "Session", "Denial"]
            .map(|name| Some(TypeRef::Declaration(name.to_owned())))
    );
}

#[test]
fn should_reject_a_refusal_that_is_no_enumeration_or_union() {
    let source =
        ProtocolFixture::build_source("refuse S; client C {} provider D {}", "struct S {}");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(
        message,
        "1:15: the refusal type must be a declared enumeration or union"
    );
}

#[test]
fn should_reject_a_second_payload_of_a_kind() {
    let source = ProtocolFixture::build_source("ack bool; ack bool; client C {} provider D {}", "");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(
        message,
        "1:44: the protocol declares more than one `ack` payload"
    );
}

#[test]
fn should_parse_what_security_a_protocol_needs_and_whether_it_is_signed() {
    let securities = ["security encrypted;", "security authenticated signed;"];

    let parsed_securities = securities.map(|security| {
        ProtocolFixture::expect_protocol(&ProtocolFixture::parse(&ProtocolFixture::build_source(
            &format!("{security} client C {{}} provider D {{}}"),
            "",
        )))
        .security
    });

    assert_eq!(
        parsed_securities,
        [
            Some(Security {
                level: SecurityLevel::Encryption,
                is_signed: false
            }),
            Some(Security {
                level: SecurityLevel::Authentication,
                is_signed: true
            }),
        ]
    );
}

#[test]
fn should_refuse_signed_as_a_security_level() {
    let source = ProtocolFixture::build_source("security signed; client C {} provider D {}", "");

    let parse_result = Definition::parse(&source);

    assert!(parse_result.is_err());
}

#[test]
fn should_parse_the_flavours_of_a_protocol() {
    let source = ProtocolFixture::build_source(
        "flavour stdio { health_check = off; } flavour worker { health_check = { interval = 1000, close_threshold = 5 }; } client C {} provider D {}",
        "",
    );

    let definition = ProtocolFixture::parse(&source);

    let flavours: Vec<_> = ProtocolFixture::expect_protocol(&definition)
        .flavours
        .iter()
        .map(|flavour| (flavour.transport.as_str(), flavour.health_check))
        .collect();

    assert_eq!(
        flavours,
        [
            ("stdio", Some(HealthCheckSetting::Off)),
            (
                "worker",
                Some(HealthCheckSetting::On {
                    interval: Some(1000),
                    unhealthy_threshold: None,
                    close_threshold: Some(5),
                })
            ),
        ]
    );
}

#[test]
fn should_parse_defaults_and_constants() {
    let source =
        "const LIMIT: i32 = -3;\nstruct S { a: i32 = LIMIT, b: f64 = 2.25, c: bool = true }";

    let definition = ProtocolFixture::parse(source);

    let fields = ProtocolFixture::find_struct_fields(&definition, "S");
    let defaults: Vec<_> = fields.iter().map(|field| field.default.clone()).collect();

    assert_eq!(
        defaults,
        [
            Some(Literal::Name("LIMIT".to_owned())),
            Some(Literal::Number("2.25".to_owned())),
            Some(Literal::Bool(true)),
        ]
    );
    assert_eq!(
        definition.schema().resolve_default(&fields[0]),
        Some(Value::Integer(-3))
    );
    assert_eq!(definition.schema().constants()[0].name, "LIMIT");
}

#[test]
fn should_read_the_timeouts_of_messages_in_their_units() {
    let source = ProtocolFixture::build_source(
        "client C {} provider D { message A {} -> u8 timeout 5s message B {} -> u8 timeout 250ms message E {} -> u8 timeout 2m message F {} -> u8 timeout 40 message G {} -> u8 }",
        "",
    );

    let definition = ProtocolFixture::parse(&source);

    let timeouts: Vec<_> = ProtocolFixture::expect_protocol(&definition)
        .messages()
        .iter()
        .map(|message| message.timeout)
        .collect();

    assert_eq!(
        timeouts,
        [Some(5_000), Some(250), Some(120_000), Some(40), None]
    );
}

#[test]
fn should_read_the_timeout_and_the_most_a_message_takes_of_a_flavour() {
    let source = ProtocolFixture::build_source(
        "flavour http { timeout = 30s; max_message = 4MiB; health_check = { interval = 2s }; } client C {} provider D {}",
        "",
    );

    let definition = ProtocolFixture::parse(&source);

    let flavour = &ProtocolFixture::expect_protocol(&definition).flavours[0];

    assert_eq!(
        (flavour.timeout, flavour.max_message, flavour.health_check),
        (
            Some(30_000),
            Some(4 << 20),
            Some(HealthCheckSetting::On {
                interval: Some(2_000),
                unhealthy_threshold: None,
                close_threshold: None,
            })
        )
    );
}

#[test]
fn should_reject_a_timeout_of_a_notification() {
    let source =
        ProtocolFixture::build_source("client C {} provider D { message A {} timeout 5s }", "");

    let message = ProtocolFixture::expect_error_message(Definition::parse(&source));

    assert_eq!(
        message,
        "1:72: `A` is a notification, so it has no response to time out"
    );
}

#[test]
fn should_reject_durations_and_sizes_out_of_range_or_of_other_units() {
    let settings = ["timeout = 5h", "timeout = 0s", "max_message = 8GiB"];

    let messages = settings.map(|setting| {
        ProtocolFixture::expect_error_message(Definition::parse(&ProtocolFixture::build_source(
            &format!("flavour http {{ {setting}; }} client C {{}} provider D {{}}"),
            "",
        )))
    });

    assert_eq!(
        messages,
        [
            "1:59: `h` isn't a unit of a duration; use `ms`, `s`, `m`",
            "1:59: `0s` is out of range; a duration must be between 1 and 4,294,967,295",
            "1:63: `8GiB` is out of range; a size must be between 1 and 4,294,967,295",
        ]
    );
}
