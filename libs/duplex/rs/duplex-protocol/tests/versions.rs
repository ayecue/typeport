use duplex_protocol::Role;
use typedef_schema::TypeKind;

use crate::support::definition::ProtocolFixture;
use crate::support::versions::{PROTOCOL, VersionFixture};

#[test]
fn should_give_fields_added_by_a_minor_its_minor() {
    let sources = [
        format!("{PROTOCOL}struct Point {{ x: f64 }}"),
        format!("{PROTOCOL}struct Point {{ x: f64, y?: f64 }}"),
        format!("{PROTOCOL}struct Point {{ x: f64, y?: f64, z?: f64 }}"),
    ];

    let versions = VersionFixture::build_history(&[
        (1, 0, &sources[0]),
        (1, 1, &sources[1]),
        (1, 2, &sources[2]),
    ])
    .expect("the comparison accepts fields appended by minors");

    assert_eq!(
        VersionFixture::collect_field_minors(&versions, 1, "Point"),
        [0, 1, 2]
    );
}

#[test]
fn should_reject_a_minor_renaming_a_type_a_message_reaches() {
    let older = format!("{PROTOCOL}struct Point {{ x: f64 }}");
    let newer = "use core 1.0;\nprotocol P = \"p\" { client C { message Note { point: Spot } } provider D {} }\nstruct Spot { x: f64, up?: f64 }";

    assert_eq!(
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, &older),
            (1, 1, newer)
        ])),
        "test/1.1.protocol:3:1: renames the type `Point` to `Spot`; only a new major version (2.0) may do that"
    );
}

#[test]
fn should_reject_a_minor_renaming_a_field_variant_or_member() {
    let changes = [
        "struct S { b: u8 }\nunion U { X }\nenum E { M }",
        "struct S { a: u8 }\nunion U { Y }\nenum E { M }",
        "struct S { a: u8 }\nunion U { X }\nenum E { N }",
    ];

    let messages = changes.map(|change| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, "struct S { a: u8 }\nunion U { X }\nenum E { M }"),
            (1, 1, change),
        ]))
    });

    assert_eq!(
        messages.map(|message| message.split(": ").nth(1).map(str::to_owned)),
        [
            "renames the field `a` to `b`; only a new major version (2.0) may do that",
            "renames the variant `X` to `Y`; only a new major version (2.0) may do that",
            "renames the member `M` to `N`; only a new major version (2.0) may do that",
        ]
        .map(|message| Some(message.to_owned()))
    );
}

#[test]
fn should_give_messages_variants_and_members_added_by_a_minor_its_minor() {
    let sources = [
        (
            1,
            0,
            "use core 1.0;\nprotocol P = \"p\" { client C { message A { u: U, e: E } } provider D { message B {} } }\nunion U { X }\nenum E { One }",
        ),
        (
            1,
            1,
            "use core 1.0;\nprotocol P = \"p\" { client C { message A { u: U, e: E } message A2 {} } provider D { message B {} } }\nunion U { X, Y(string) }\nenum E { One, Two }",
        ),
    ];

    let versions = VersionFixture::build_history(&sources)
        .expect("the comparison accepts appended messages, variants, and members");

    let latest = versions
        .find_major(1)
        .expect("the versions have major 1")
        .latest();
    let (definition, additions) = (&latest.definition, &latest.additions);
    let messages: Vec<(&str, u16)> = ProtocolFixture::expect_protocol(definition)
        .messages()
        .iter()
        .map(|message| {
            (
                message.name.as_str(),
                additions.resolve_message_minor(message),
            )
        })
        .collect();

    assert_eq!(messages, [("A", 0), ("A2", 1), ("B", 0)]);

    let TypeKind::Union(variants) = &definition
        .schema()
        .find_declaration("U")
        .expect("the latest definition declares `U`")
        .kind
    else {
        panic!("a union");
    };

    assert_eq!(
        variants
            .iter()
            .map(|variant| additions.types().resolve_variant_minor(variant))
            .collect::<Vec<_>>(),
        [0, 1]
    );

    let TypeKind::Enumeration(members) = &definition
        .schema()
        .find_declaration("E")
        .expect("the latest definition declares `E`")
        .kind
    else {
        panic!("an enumeration");
    };

    assert_eq!(
        members
            .iter()
            .map(|member| additions.types().resolve_member_minor(member))
            .collect::<Vec<_>>(),
        [0, 1]
    );
}

#[test]
fn should_let_a_minor_add_messages_to_either_peer() {
    let sources = [
        (
            1,
            0,
            "use core 1.0;\nprotocol P = \"p\" { client C { message A {} } provider D { message B {} } }",
        ),
        (
            1,
            1,
            "use core 1.0;\nprotocol P = \"p\" { client C { message A {} message A2 {} } provider D { message B {} message B2 {} } }",
        ),
    ];

    let versions = VersionFixture::build_history(&sources)
        .expect("the comparison accepts messages appended for either peer");

    let latest = versions
        .latest()
        .expect("the versions have a latest version");
    let ids: Vec<(&str, u32, Role)> = ProtocolFixture::expect_protocol(&latest.definition)
        .messages()
        .iter()
        .map(|message| (message.name.as_str(), message.id, message.receiver))
        .collect();

    assert_eq!(
        ids,
        [
            ("A", 0, Role::Client),
            ("A2", 1, Role::Client),
            ("B", 0, Role::Provider),
            ("B2", 1, Role::Provider),
        ]
    );
}

#[test]
fn should_reject_a_minor_adding_a_required_field() {
    let sources = [
        (1, 0, "struct S { a: u8 }"),
        (1, 1, "struct S { a: u8, b: u8 }"),
    ];

    let message = ProtocolFixture::expect_error_message(VersionFixture::build_history(&sources));

    assert_eq!(
        message,
        "test/1.1.protocol:1:19: adds the field `b` without making it optional, giving it a default or filling it; a minor version may only add fields that older peers can omit; only a new major version (2.0) may do that"
    );
}

#[test]
fn should_let_a_minor_add_a_field_with_a_default() {
    let sources = [
        (1, 0, "struct S { a: u8 }"),
        (1, 1, "struct S { a: u8, b: u8 = 3 }"),
    ];

    let versions = VersionFixture::build_history(&sources)
        .expect("the comparison accepts an appended field with a default");

    assert_eq!(
        VersionFixture::collect_field_minors(&versions, 1, "S"),
        [0, 1]
    );
}

#[test]
fn should_reject_a_minor_changing_a_default() {
    let newer = [
        "struct S { a: u8 = 4 }",
        "struct S { a: u8 }",
        "const A: u8 = 4;\nstruct S { a: u8 = A }",
    ];

    let messages = newer.map(|newer| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, "const A: u8 = 3;\nstruct S { a: u8 = A }"),
            (1, 1, newer),
        ]))
    });

    assert!(
        messages.iter().all(|message| message
            .contains("changes the default of `a`; only a new major version (2.0) may do that")),
        "{messages:?}"
    );
}

#[test]
fn should_let_a_minor_change_a_constant_no_default_names() {
    let sources = [
        (1, 0, "const A: u8 = 3;\nstruct S { a: u8 }"),
        (1, 1, "const A: u8 = 4;\nstruct S { a: u8 }"),
    ];

    let result = VersionFixture::build_history(&sources);

    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn should_reject_a_minor_breaking_the_layout() {
    let changes = [
        "struct S { b?: u8, a: u8 }",
        "struct S { a: u16 }",
        "struct S { a?: u8 }",
        "struct S {}",
        "union S { A }",
    ];

    let messages = changes.map(|change| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, "struct S { a: u8 }"),
            (1, 1, change),
        ]))
    });

    assert_eq!(
        messages.map(|message| message.split(": ").nth(1).map(str::to_owned)),
        [
            "renames the field `a` to `b`; only a new major version (2.0) may do that",
            "changes the type of `a`; only a new major version (2.0) may do that",
            "changes whether `a` is optional; only a new major version (2.0) may do that",
            "removes the field `a`; only a new major version (2.0) may do that",
            "changes whether `S` is a struct, a union or an enumeration; only a new major version (2.0) may do that",
        ]
        .map(|message| Some(message.to_owned()))
    );
}

#[test]
fn should_reject_a_minor_changing_how_a_message_streams() {
    let format_protocol = |message: &str| {
        format!(
            "use core 1.0;\nprotocol P = \"p\" {{ client C {{ {message} }} provider D {{}} }}\nstruct S {{}}"
        )
    };
    let old = format_protocol("message R { items: Stream<u8> } -> Stream(S, _)<u8>");
    let changes = [
        "message R { items: Stream<u8> } -> u8",
        "message R { items: Stream<u8> } -> Stream<u8>",
        "message R { items: Stream(_, S)<u8> } -> Stream(S, _)<u8>",
        "message R {} -> Stream(S, _)<u8>",
        "message R { items: Stream<u16> } -> Stream(S, _)<u8>",
    ];

    let messages = changes.map(|change| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, &old),
            (1, 1, &format_protocol(change)),
        ]))
    });

    assert_eq!(
        messages.map(|message| message.split(": ").nth(1).map(str::to_owned)),
        [
            "changes whether `R` streams its response; only a new major version (2.0) may do that",
            "changes whether the response of `R` has a value at its start; only a new major version (2.0) may do that",
            "changes whether the stream of `R` has a value at its end; only a new major version (2.0) may do that",
            "changes whether `R` streams; only a new major version (2.0) may do that",
            "changes the type of the items of the stream of `R`; only a new major version (2.0) may do that",
        ]
        .map(|message| Some(message.to_owned()))
    );
}

#[test]
fn should_let_a_minor_add_variants_to_the_items_of_a_stream() {
    let format_protocol = |variants: &str| {
        format!(
            "use core 1.0;\nprotocol P = \"p\" {{ client C {{ message R {{}} -> Stream<Delta> }} provider D {{}} }}\nunion Delta {{ {variants} }}"
        )
    };
    let (older, newer) = (
        format_protocol("Text(string)"),
        format_protocol("Text(string), Done"),
    );

    let result = VersionFixture::build_history(&[(1, 0, &older), (1, 1, &newer)]);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_reject_a_minor_changing_or_removing_members() {
    let changes = ["enum E { A = 2, B = 1 }", "enum E { A = 1 }"];

    let messages = changes.map(|change| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (1, 0, "enum E { A = 1, B = 2 }"),
            (1, 1, change),
        ]))
    });

    assert!(
        messages[0].contains("changes the value of `A`"),
        "{messages:?}"
    );
    assert!(
        messages[1].contains("removes the member `B`"),
        "{messages:?}"
    );
}

#[test]
fn should_reject_a_minor_adding_to_what_a_handshake_carries() {
    let sources = [
        (
            1,
            0,
            "use core 1.0;\nprotocol P = \"p\" { open Login; client C {} provider D {} }\nstruct Login { user: string }",
        ),
        (
            1,
            1,
            "use core 1.0;\nprotocol P = \"p\" { open Login; client C {} provider D {} }\nstruct Login { user: string, token?: string }",
        ),
    ];

    let message = ProtocolFixture::expect_error_message(VersionFixture::build_history(&sources));

    assert!(
        message.contains("adds `token` to a handshake payload"),
        "{message}"
    );
}

#[test]
fn should_reject_a_minor_moving_to_another_core_major() {
    let sources = [
        (
            1,
            0,
            "use core 1.0;\nprotocol P = \"p\" { client C {} provider D {} }",
        ),
        (
            1,
            1,
            "use core 2.0;\nprotocol P = \"p\" { client C {} provider D {} }",
        ),
    ];

    let message = ProtocolFixture::expect_error_message(VersionFixture::build_history(&sources));

    assert!(
        message.contains("uses core 2.0, a different major than the previous version's core 1.0"),
        "{message}"
    );
}

#[test]
fn should_let_a_new_major_change_anything() {
    let sources = [
        (1, 0, "struct S { a: u8 }"),
        (1, 1, "struct S { a: u8, b?: u8 }"),
        (2, 0, "struct S { b: u16 }"),
    ];

    let versions = VersionFixture::build_history(&sources)
        .expect("the comparison accepts changes in a new major");

    assert_eq!(
        VersionFixture::collect_field_minors(&versions, 1, "S"),
        [0, 1]
    );
    assert_eq!(VersionFixture::collect_field_minors(&versions, 2, "S"), [0]);
}

#[test]
fn should_count_each_major_s_minors_up_from_0() {
    let histories: [&[(u16, u16, &str)]; 3] = [
        &[(1, 1, "struct S {}")],
        &[(1, 0, "struct S {}"), (1, 2, "struct S {}")],
        &[(1, 0, "struct S {}"), (2, 1, "struct S {}")],
    ];

    let messages = histories.map(|sources| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(sources))
    });

    assert_eq!(
        messages,
        [
            "test: has version 1.1 where 1.0 is expected next",
            "test: has version 1.2 where 1.1 is expected next",
            "test: has version 2.1 where 2.0 is expected next",
        ]
    );
}

#[test]
fn should_change_the_fingerprint_with_the_minor_that_added_a_field() {
    let initial_history = VersionFixture::build_history(&[(1, 0, "struct S { a: u8, b?: u8 }")])
        .expect("the single version is accepted");

    let grown_history = VersionFixture::build_history(&[
        (1, 0, "struct S { a: u8 }"),
        (1, 1, "struct S { a: u8, b?: u8 }"),
    ])
    .expect("the comparison accepts an optional field appended by a minor");

    assert_ne!(
        grown_history
            .latest()
            .expect("the versions have a latest version")
            .fingerprint,
        initial_history
            .latest()
            .expect("the versions have a latest version")
            .fingerprint
    );
}

#[test]
fn should_reject_a_minor_changing_the_struct_a_struct_extends() {
    let changes = [
        "struct A { a: u8 }\nstruct C { c: u8 }\nstruct B { b: u8 }",
        "struct A { a: u8 }\nstruct C { c: u8 }\nstruct B extends C { b: u8 }",
    ];

    let messages = changes.map(|change| {
        ProtocolFixture::expect_error_message(VersionFixture::build_history(&[
            (
                1,
                0,
                "struct A { a: u8 }\nstruct C { c: u8 }\nstruct B extends A { b: u8 }",
            ),
            (1, 1, change),
        ]))
    });

    assert_eq!(
        messages.map(|message| message.split(": ").nth(1).map(str::to_owned)),
        [
            Some(
                "changes whether `B` extends a struct; only a new major version (2.0) may do that"
                    .to_owned()
            ),
            Some(
                "`C` replaces both `C` and `A`; only a new major version (2.0) may do that"
                    .to_owned()
            ),
        ]
    );
}
