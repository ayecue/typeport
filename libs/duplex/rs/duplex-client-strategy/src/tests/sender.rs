use std::any::TypeId;

use duplex_strategy::{DeliveryError, SendSession};

use crate::test_support::{FirstMessage, MismatchedLimit, TestError, TestSender, TestStrategy};
use crate::{Sender, Session};

#[test]
fn should_bind_delivery_when_snapshot_is_supported_and_catalogued() {
    let target = SendSession {
        connection: 1,
        generation: 1,
        major: 2,
        minor: 3,
        native: true,
    };
    let sender = TestSender::create(Session::new(target));

    assert_eq!(
        sender.bind_delivery::<FirstMessage, TestStrategy>(42),
        Ok(())
    );
    assert_eq!(sender.bind_types(), vec![TypeId::of::<TestStrategy>()]);

    sender.set_bind_result(Err(TestError::Delivery(DeliveryError::Overload)));
    assert_eq!(
        sender.bind_delivery::<FirstMessage, TestStrategy>(42),
        Err(TestError::Delivery(DeliveryError::Overload))
    );
    assert_eq!(sender.bind_types().len(), 2);
}

#[test]
fn should_not_bind_delivery_when_session_or_catalog_verification_fails() {
    let target = SendSession {
        connection: 1,
        generation: 1,
        major: 2,
        minor: 3,
        native: true,
    };
    let sender = TestSender::create(Session::new(target));

    assert_eq!(
        sender.bind_delivery::<MismatchedLimit, TestStrategy>(42),
        Err(TestError::Delivery(DeliveryError::Unavailable))
    );
    sender.set_session_result(Ok(Session::new(SendSession {
        native: false,
        ..target
    })));
    assert_eq!(
        sender.bind_delivery::<FirstMessage, TestStrategy>(42),
        Err(TestError::Delivery(DeliveryError::Unavailable))
    );
    sender.set_session_result(Err(TestError::Sender));
    assert_eq!(
        sender.bind_delivery::<FirstMessage, TestStrategy>(42),
        Err(TestError::Sender)
    );
    assert_eq!(sender.bind_types(), Vec::<TypeId>::new());
}
