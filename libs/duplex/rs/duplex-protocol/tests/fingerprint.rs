use crate::support::definition::{ProtocolFixture, SHOP};

#[test]
fn should_include_string_encodings_in_each_protocol_payload() {
    for payload in [
        "provider D { message Send { text: string } } client C {}",
        "provider D { message Read {} -> Stream<string> } client C {}",
        "open string; provider D { message Ping {} } client C {}",
    ] {
        let fingerprint = |ty| {
            ProtocolFixture::parse(&ProtocolFixture::build_source(
                &payload.replace("string", ty),
                "",
            ))
            .fingerprint()
        };

        assert_eq!(fingerprint("string"), fingerprint("string<utf8>"));
        assert_ne!(fingerprint("string"), fingerprint("string<utf16le>"));
    }
}

#[test]
fn should_give_the_same_definition_the_same_fingerprint() {
    let first_fingerprint = ProtocolFixture::parse(SHOP).fingerprint();

    let second_fingerprint = ProtocolFixture::parse(SHOP).fingerprint();

    assert_eq!(first_fingerprint, second_fingerprint);
}

#[test]
fn should_exclude_docs_and_comments_from_the_fingerprint() {
    let plain_fingerprint = ProtocolFixture::parse("struct Point { x: f64, y: f64 }").fingerprint();
    let documented_source =
        "/// A point.\nstruct Point { /// Across.\n x: f64, y: f64 } // The end.";

    let fingerprint_with_docs = ProtocolFixture::parse(documented_source).fingerprint();

    assert_eq!(fingerprint_with_docs, plain_fingerprint);
}

#[test]
fn should_exclude_the_statuses_of_versions_from_the_fingerprint() {
    let current_fingerprint = ProtocolFixture::parse("struct S { a: u8 }").fingerprint();

    let status_fingerprint =
        ProtocolFixture::parse("deprecated 1.0 \"obsolete soon\";\nstruct S { a: u8 }")
            .fingerprint();

    assert_eq!(status_fingerprint, current_fingerprint);
}

#[test]
fn should_exclude_a_protocol_s_names_from_the_fingerprint() {
    let compute_fingerprint = |message: &str, field: &str, ty: &str| {
        ProtocolFixture::parse(&ProtocolFixture::build_source(
            &format!(
                "client C {{ message {message} {{ {field}: {ty} }} -> {ty} }} provider D {{}}"
            ),
            &format!("struct {ty} {{ value: u8 }}"),
        ))
        .fingerprint()
    };
    let original_fingerprint = compute_fingerprint("Request", "body", "Body");

    let renamed_fingerprint = compute_fingerprint("Query", "question", "Question");

    assert_eq!(renamed_fingerprint, original_fingerprint);
}

#[test]
fn should_change_the_fingerprint_with_the_layout() {
    let base_fingerprint = ProtocolFixture::parse("struct Point { x: f64, y: f64 }").fingerprint();
    let changes = [
        "struct Point { x: f32, y: f64 }",
        "struct Point { x: f64, y?: f64 }",
        "struct Point { x: f64, y: f64? }",
        "struct Point { x: f64, y: f64, z: f64 }",
        "struct Spot { x: f64, y: f64 }",
    ];

    let changed_fingerprints = changes.map(|source| ProtocolFixture::parse(source).fingerprint());

    assert!(
        changed_fingerprints
            .iter()
            .all(|fingerprint| *fingerprint != base_fingerprint)
    );
}

#[test]
fn should_change_the_fingerprint_with_what_a_response_fails_with() {
    let responses = ["bool", "Result<bool, E>", "Result<bool, F>"];

    let fingerprints = responses.map(|response| {
        ProtocolFixture::parse(&ProtocolFixture::build_source(
            &format!("client C {{ message R {{}} -> {response} }} provider D {{}}"),
            "enum E { A }\nenum F { A, B }",
        ))
        .fingerprint()
    });

    assert_ne!(fingerprints[0], fingerprints[1]);
    assert_ne!(fingerprints[1], fingerprints[2]);
}

#[test]
fn should_change_the_fingerprint_with_what_streams() {
    let messages = [
        "message R {} -> u8",
        "message R {} -> Stream<u8>",
        "message R {} -> Stream(S, _)<u8>",
        "message R {} -> Stream(_, S)<u8>",
        "message R { items: Stream<u8> } -> u8",
        "message R { items: Stream(_, S)<u8> } -> u8",
    ];

    let fingerprints = messages.map(|message| {
        ProtocolFixture::parse(&ProtocolFixture::build_source(
            &format!("client C {{ {message} }} provider D {{}}"),
            "struct S {}",
        ))
        .fingerprint()
    });

    for (index, fingerprint) in fingerprints.iter().enumerate() {
        assert!(
            !fingerprints[..index].contains(fingerprint),
            "{index}: {fingerprints:?}"
        );
    }
}

#[test]
fn should_change_the_fingerprint_with_the_receiver_of_a_message() {
    let bodies = [
        "client C { message N {} } provider D {}",
        "client C {} provider D { message N {} }",
    ];

    let fingerprints = bodies
        .map(|body| ProtocolFixture::parse(&ProtocolFixture::build_source(body, "")).fingerprint());

    assert_ne!(fingerprints[0], fingerprints[1]);
}

#[test]
fn should_change_the_fingerprint_with_the_handshake() {
    let bodies = [
        "client C {} provider D {}",
        "open string; client C {} provider D {}",
        "ack string; client C {} provider D {}",
    ];

    let fingerprints = bodies
        .map(|body| ProtocolFixture::parse(&ProtocolFixture::build_source(body, "")).fingerprint());

    assert_ne!(fingerprints[0], fingerprints[1]);
    assert_ne!(fingerprints[1], fingerprints[2]);
}

#[test]
fn should_hash_the_channel_name_for_its_id() {
    let definition = ProtocolFixture::parse(SHOP);

    let id = ProtocolFixture::expect_protocol(&definition).channel_id();

    assert_eq!(id, 0xa847_e0a9);
}

#[test]
fn should_change_the_fingerprint_with_the_values_of_members() {
    let sources = [
        "enum E { A, B }",
        "enum E { A = 0, B = 1 }",
        "enum E { A = 1, B = 2 }",
    ];

    let fingerprints = sources.map(|source| ProtocolFixture::parse(source).fingerprint());

    assert_eq!(fingerprints[0], fingerprints[1]);
    assert_ne!(fingerprints[1], fingerprints[2]);
}

#[test]
fn should_change_the_fingerprint_with_a_default_but_not_a_constant_it_doesn_t_name() {
    let sources = [
        "struct S { a: u8 }",
        "struct S { a: u8 = 1 }",
        "struct S { a: u8 = 2 }",
        "const A: u8 = 9;\nstruct S { a: u8 }",
    ];

    let [
        plain_fingerprint,
        defaulted_fingerprint,
        other_fingerprint,
        constant_fingerprint,
    ] = sources.map(|source| ProtocolFixture::parse(source).fingerprint());

    assert_ne!(plain_fingerprint, defaulted_fingerprint);
    assert_ne!(defaulted_fingerprint, other_fingerprint);
    assert_eq!(plain_fingerprint, constant_fingerprint);
}

#[test]
fn should_exclude_timeouts_and_flavours_from_the_fingerprint() {
    let untimed_fingerprint = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "client C {} provider D { message A {} -> u8 }",
        "",
    ))
    .fingerprint();

    let timed_fingerprint = ProtocolFixture::parse(&ProtocolFixture::build_source(
        "flavour http { timeout = 30s; max_message = 1MiB; } client C {} provider D { message A {} -> u8 timeout 5s }",
        "",
    ))
    .fingerprint();

    assert_eq!(timed_fingerprint, untimed_fingerprint);
}

#[test]
fn should_tell_an_extended_struct_from_a_flattened_one() {
    let extension_fingerprint =
        ProtocolFixture::parse("struct A { a: u8 }\nstruct B extends A { b: u8 }").fingerprint();

    let flatten_fingerprint =
        ProtocolFixture::parse("struct A { a: u8 }\nstruct B { flatten a: A, b: u8 }")
            .fingerprint();

    assert_ne!(extension_fingerprint, flatten_fingerprint);
}
