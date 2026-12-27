use crate::{Definition, MessageSegment, Role, Symbol};

#[test]
fn should_classify_all_message_segments_and_assign_distinct_names_descriptions() {
    use MessageSegment::{
        Failure, Message, MessageEnd, MessageItem, ResponseEnd, ResponseItem, ResponseStart,
    };

    let expected = [
        (Message, "Message", "message", false),
        (MessageItem, "MessageItem", "message stream item", false),
        (MessageEnd, "MessageEnd", "message stream end", false),
        (
            ResponseStart,
            "ResponseStart",
            "response stream start",
            true,
        ),
        (ResponseItem, "ResponseItem", "response stream item", true),
        (ResponseEnd, "ResponseEnd", "response", true),
        (Failure, "Failure", "failure", true),
    ];

    assert_eq!(MessageSegment::ALL, expected.map(|(segment, ..)| segment));
    for (segment, pascal, description, response) in expected {
        assert_eq!(segment.to_pascal(), pascal);
        assert_eq!(segment.describe(), description);
        assert_eq!(segment.is_response(), response);
    }
}

#[test]
fn should_compose_protocol_peer_and_migration_symbol_names_from_declarations() {
    let source = r#"use core 1.0;
protocol Echo = "echo" {
    provider Responder { message Ask { value: u32 } -> u32 }
    client Caller { message Notify { text: string } }
}"#;
    let definition = Definition::parse(source).expect("definition parses");
    let protocol = definition.protocol().expect("protocol declared");
    let peer = protocol.find_peer(Role::Provider);

    assert_eq!(Symbol::Peers(protocol).to_pascal(), "EchoPeer");
    assert_eq!(Symbol::Handshake(protocol).to_pascal(), "EchoHandshake");
    assert_eq!(Symbol::Router(peer).to_pascal(), "ResponderRouter");
    assert_eq!(Symbol::Channel(peer).to_pascal(), "ResponderChannel");
    assert_eq!(
        Symbol::Notification(peer).to_pascal(),
        "ResponderNotification"
    );
    assert_eq!(
        Symbol::Migration(protocol, 12).to_pascal(),
        "EchoMigration12"
    );
    assert_eq!(Symbol::Declaration("OrderItem").to_pascal(), "OrderItem");
}
