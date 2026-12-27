use typedef_core::Validation;

use crate::{Capabilities, MessageRequirementTable, MessageSegment, Role, SecurityLevel};

#[test]
fn should_combine_and_check_role_and_requirement_capabilities() {
    let persistent_client = Capabilities::CLIENT.with(Capabilities::PERSISTENT);

    assert!(Capabilities::NONE.contains(Capabilities::NONE));
    assert!(persistent_client.contains(Capabilities::CLIENT));
    assert!(persistent_client.supports(Role::Client, Capabilities::NONE));
    assert!(persistent_client.supports(Role::Client, Capabilities::PERSISTENT));
    assert!(!persistent_client.supports(Role::Provider, Capabilities::NONE));
    assert!(!Capabilities::CLIENT.supports(Role::Client, Capabilities::PERSISTENT));
    assert!(!Capabilities::PROVIDER.supports(Role::Client, Capabilities::NONE));

    assert!(Capabilities::DUPLEX.supports(Role::Provider, Capabilities::PROVIDER));
    assert!(Capabilities::DUPLEX.supports(Role::Provider, Capabilities::PERSISTENT));
    assert_eq!(
        persistent_client.without(Capabilities::PERSISTENT),
        Capabilities::CLIENT
    );
    assert_eq!(
        persistent_client.with(Capabilities::PROVIDER),
        Capabilities::DUPLEX
    );
}

#[test]
fn should_order_security_levels_from_none_to_authentication() {
    assert_eq!(SecurityLevel::default(), SecurityLevel::None);
    assert!(SecurityLevel::None < SecurityLevel::Encryption);
    assert!(SecurityLevel::Encryption < SecurityLevel::Authentication);
}

#[test]
fn should_select_segment_validations_and_item_collections_separately() {
    let integer = Validation::Integer { min: 1, max: 9 };
    let length = Validation::Length {
        min: 2,
        max: 8,
        pattern: None,
    };
    let table = MessageRequirementTable {
        limit: 4096,
        message_item_size: Some(16),
        response_item_size: Some(32),
        message_items: integer,
        response_items: length,
        message_item: Validation::Integer { min: 2, max: 3 },
        message_end: Validation::Integer { min: 4, max: 5 },
        response_start: Validation::Integer { min: 6, max: 7 },
        response_item: Validation::Integer { min: 8, max: 9 },
        response_end: Validation::Integer { min: 10, max: 11 },
        failure: Validation::Integer { min: 12, max: 13 },
    };

    assert_eq!(MessageRequirementTable::DEFAULT_LIMIT, 64 * 1024);
    assert_eq!(MessageRequirementTable::NONE.limit, 64 * 1024);
    assert_eq!(MessageRequirementTable::NONE.message_item_size, None);
    assert_eq!(MessageRequirementTable::NONE.response_item_size, None);

    assert!(matches!(
        table.validation(MessageSegment::Message),
        Validation::Any
    ));
    assert!(matches!(
        table.validation(MessageSegment::MessageItem),
        Validation::Integer { min: 2, max: 3 }
    ));
    assert!(matches!(
        table.validation(MessageSegment::MessageEnd),
        Validation::Integer { min: 4, max: 5 }
    ));
    assert!(matches!(
        table.validation(MessageSegment::ResponseStart),
        Validation::Integer { min: 6, max: 7 }
    ));
    assert!(matches!(
        table.validation(MessageSegment::ResponseItem),
        Validation::Integer { min: 8, max: 9 }
    ));
    assert!(matches!(
        table.validation(MessageSegment::ResponseEnd),
        Validation::Integer { min: 10, max: 11 }
    ));
    assert!(matches!(
        table.validation(MessageSegment::Failure),
        Validation::Integer { min: 12, max: 13 }
    ));

    assert!(matches!(
        table.find_items(MessageSegment::MessageItem),
        Validation::Integer { min: 1, max: 9 }
    ));
    assert!(matches!(
        table.find_items(MessageSegment::ResponseItem),
        Validation::Length { min: 2, max: 8, .. }
    ));
    for segment in [
        MessageSegment::Message,
        MessageSegment::MessageEnd,
        MessageSegment::ResponseStart,
        MessageSegment::ResponseEnd,
        MessageSegment::Failure,
    ] {
        assert!(matches!(table.find_items(segment), Validation::Any));
    }
}
