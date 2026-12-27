use duplex_core::{ConnectionId, ErrorCode};

use crate::forwarder::RelayClose;

#[test]
fn should_keep_the_first_close_reason_and_finish_once() {
    let close = RelayClose::default();

    assert_eq!(close.connection(), None);
    assert_eq!(close.close_reason(), None);
    assert!(!close.has_pending_close());
    assert!(!close.is_closed());

    assert!(close.begin_close(ErrorCode::Overload));
    assert_eq!(close.close_reason(), Some(ErrorCode::Overload));
    assert!(!close.begin_close(ErrorCode::Timeout));
    assert_eq!(close.close_reason(), Some(ErrorCode::Overload));
    assert!(!close.is_closed());

    close.finish_close();
    assert!(close.is_closed());
    assert!(!close.begin_close(ErrorCode::Timeout));
}

#[test]
fn should_take_connections_and_move_remote_close_to_pending_state() {
    let close = RelayClose::default();
    let first = ConnectionId::new(11).unwrap();
    let second = ConnectionId::new(12).unwrap();

    assert_eq!(close.begin_remote_close(), None);
    assert!(!close.has_pending_close());

    close.set_connection(Some(first));
    assert_eq!(close.connection(), Some(first));
    close.set_connection(Some(second));
    assert_eq!(close.connection(), Some(second));
    assert_eq!(close.take_connection(), Some(second));
    assert_eq!(close.take_connection(), None);

    close.set_connection(Some(first));
    assert_eq!(close.begin_remote_close(), Some(first));
    assert_eq!(close.connection(), None);
    assert!(close.has_pending_close());
    assert_eq!(close.begin_remote_close(), None);
    assert!(close.has_pending_close());

    assert_eq!(close.take_pending_close(), Some(first));
    assert!(!close.has_pending_close());
    assert_eq!(close.take_pending_close(), None);
}
