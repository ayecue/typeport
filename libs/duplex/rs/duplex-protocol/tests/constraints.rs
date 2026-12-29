use duplex_protocol::Definition;

use crate::support::definition::{ProtocolFixture, SHOP};

#[test]
fn should_accept_a_consistent_definition() {
    let source = SHOP;

    let result = Definition::parse(source);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_reject_a_failure_that_is_no_enumeration_or_union() {
    let failures = ["string", "S", "list<E>", "E?"];

    let messages = failures.map(|failure| {
        ProtocolFixture::expect_error_message(Definition::parse(&ProtocolFixture::build_source(
            &format!("client C {{ message R {{}} -> Result<bool, {failure}> }} provider D {{}}"),
            "struct S {}\nenum E { A }",
        )))
    });

    assert!(
        messages.iter().all(|message| message
            == "1:45: a response's failure type must be a declared enumeration or union"),
        "{messages:?}"
    );
}

#[test]
fn should_accept_a_failure_of_a_union() {
    let source = "use core 1.0; protocol P = \"p\" { client C { message R {} -> Result<bool, U> } provider D {} }\nunion U { A(string) }";

    let result = Definition::parse(source);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_reject_an_undeclared_type() {
    let source = "struct S { a: list<Missing> }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "1:12: no type `Missing` is declared");
}

#[test]
fn should_reject_a_name_declared_twice() {
    let source = "struct S {}\nenum S { A }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "2:1: `S` is declared twice");
}

#[test]
fn should_reject_a_type_named_like_a_generated_router() {
    let source =
        "use core 1.0; protocol P = \"p\" { client C {} provider D {} }\nstruct CRouter {}";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "1:34: `CRouter` is declared twice");
}

#[test]
fn should_reject_a_field_declared_twice_through_a_flattened_struct() {
    let source = "struct Inner { a: bool }\nstruct Outer { a: u8, flatten inner: Inner }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "1:16: the field `a` is declared twice");
}

#[test]
fn should_reject_flattening_what_is_no_struct() {
    let source = "enum E { A }\nstruct S { flatten e: E }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "2:12: the flattened field `e` must be a struct type, and can't be optional or nullable"
    );
}

#[test]
fn should_reject_a_type_containing_itself() {
    let source = "union Tree { Leaf, Node(Tree?) }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:1: the type `Tree` contains itself; wrap the reference in a `list` or `record`"
    );
}

#[test]
fn should_accept_a_type_containing_itself_in_a_list() {
    let source = "union Tree { Leaf, Node(list<Tree>) }";

    let result = Definition::parse(source);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_reject_names_in_the_wrong_case() {
    let sources = ["struct S { newLine: bool }", "union U { lower }"];

    let messages =
        sources.map(|source| ProtocolFixture::expect_error_message(Definition::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: the field name `newLine` must be snake_case",
            "1:11: the name `lower` must be PascalCase",
        ]
    );
}

#[test]
fn should_reject_a_union_without_variants() {
    let source = "union U {}";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "1:1: the union `U` requires at least one variant");
}

#[test]
fn should_reject_values_given_to_some_members_only() {
    let source = "enum E { A = 1, B }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:17: the enumeration `E` assigns values to only some members; assign every member a value, or none"
    );
}

#[test]
fn should_reject_a_value_given_twice() {
    let source = "enum E { A = 1, B = 1 }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(
        message,
        "1:17: the value 1 is already used by the member `A`"
    );
}

#[test]
fn should_accept_defaults_of_their_fields_types() {
    let source = "const LIMIT: u16 = 300;\nconst NAME: string = \"n\";\nenum E { A = 1, B = 4 }\nstruct S { a: u16 = LIMIT, b: string = NAME, c: E = B, d: f32 = -1.5, e: char = \"x\", f: bool = false, g: list<u8>? = null, h: i8 = -128 }";

    let result = Definition::parse(source);

    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn should_reject_a_default_of_another_type() {
    let sources = [
        "struct S { a: u8 = 256 }",
        "struct S { a: u8 = -1 }",
        "struct S { a: u8 = 1.5 }",
        "struct S { a: string = 1 }",
        "struct S { a: char = \"ab\" }",
        "struct S { a: E = C }\nenum E { A }",
        "struct S { a: list<u8> = 1 }",
        "struct S { a: list<bytes> = [] }",
        "struct S { a?: u8 = 1 }",
        "const A: u16 = 1;\nstruct S { a: u8 = A }",
    ];

    let messages =
        sources.map(|source| ProtocolFixture::expect_error_message(Definition::parse(source)));

    assert_eq!(
        messages,
        [
            "1:12: invalid default for `a`: the number is outside the range of u8",
            "1:12: invalid default for `a`: the number is outside the range of u8",
            "1:12: invalid default for `a`: expected an integer",
            "1:12: invalid default for `a`: expected a value of type string",
            "1:12: invalid default for `a`: expected a single character",
            "1:12: invalid default for `a`: `E` has no member `C`",
            "1:12: invalid default for `a`: expected a value of type list<u8>",
            "1:12: the field `a` has type list<bytes>, so its only allowed default is `null`; defaults are booleans, characters, strings, numbers, enumeration members, lists and records of them, and `{}` for a struct's defaults",
            "1:12: the field `a` has a default, so it can't be optional or flattened",
            "2:12: invalid default for `a`: the constant `A` is not of type u8",
        ]
    );
}

#[test]
fn should_reject_constants_that_break_their_rules() {
    let sources = [
        "const limit: u8 = 1;",
        "const A: u8 = 1;\nconst A: u8 = 2;",
        "const A: list<u8> = 1;",
        "const A: u8 = 1;\nconst B: u8 = A;",
    ];

    let messages =
        sources.map(|source| ProtocolFixture::expect_error_message(Definition::parse(source)));

    assert_eq!(
        messages,
        [
            "1:1: the constant name `limit` must be CAPITALIZED_SNAKE_CASE",
            "2:1: the constant `A` is declared twice",
            "1:1: the constant `A` has type list<u8>, but constants must be booleans, characters, strings, numbers or enumeration members",
            "2:1: the constant `B` must be a value, not a reference to another constant",
        ]
    );
}

#[test]
fn should_reject_a_flavour_declared_twice() {
    let source = "use core 1.0; protocol P = \"p\" { flavour stdio { health_check = off; } flavour stdio {} client C {} provider D {} }";

    let message = ProtocolFixture::expect_error_message(Definition::parse(source));

    assert_eq!(message, "1:72: the flavour of `stdio` is declared twice");
}
