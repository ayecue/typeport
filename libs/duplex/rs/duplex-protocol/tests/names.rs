use duplex_protocol::{Role, Symbol};

use crate::support::definition::{ProtocolFixture, SHOP};

#[test]
fn should_name_a_field_in_each_casing() {
    let definition = ProtocolFixture::parse("struct S { new_line: bool }");
    let field = &ProtocolFixture::find_struct_fields(&definition, "S")[0];

    let name = Symbol::Field(field).name();

    assert_eq!(
        [name.to_pascal(), name.to_camel(), name.to_snake()],
        ["NewLine", "newLine", "new_line"]
    );
}

#[test]
fn should_name_what_is_generated_for_a_protocol() {
    let definition = ProtocolFixture::parse(SHOP);
    let protocol = ProtocolFixture::expect_protocol(&definition);
    let peer = protocol.find_peer(Role::Provider);
    let order = &protocol.messages()[0];

    let names = [
        Symbol::Peers(protocol).to_pascal(),
        Symbol::Router(peer).to_pascal(),
        Symbol::Channel(peer).to_pascal(),
        Symbol::Handler(order).name().to_camel(),
        Symbol::Handler(order).name().to_snake(),
    ];

    assert_eq!(
        names,
        [
            "ShopPeer",
            "CounterRouter",
            "CounterChannel",
            "handleOrder",
            "handle_order"
        ]
    );
}

#[test]
fn should_case_a_declared_name_from_its_pascal_case() {
    let declared_name = "ReadKey";

    let name = Symbol::Declaration(declared_name).name();

    assert_eq!(
        [name.to_pascal(), name.to_camel(), name.to_snake()],
        ["ReadKey", "readKey", "read_key"]
    );
}
