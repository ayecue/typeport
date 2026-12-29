use std::pin::pin;
use std::task::{Context, Poll, Waker};

use duplex_client_driver_worker::ClientWorker;
use duplex_core::{ErrorCode, Role};
use duplex_transport::{Driver, FailureCategory, TransportEnd};
#[cfg(feature = "security")]
use duplex_transport::{Security, SecurityRole};
use duplex_transport_worker::PostMessageDriver;
use wasm_bindgen::JsValue;

use crate::support::web::Port;

#[test]
fn should_drain_synchronous_transfers_with_duplicate_receipts() {
    let (source, target) = Port::link_pair();

    target.set_duplicate_receipts(true);

    let remote = target.open();
    let local = source.open();
    let mut context = Context::from_waker(Waker::noop());
    let (relay, peer) = Port::spawn_relay(&local, Role::Client);
    let (mut sender, _receiver) = peer.split();
    let mut relay = pin!(relay);

    for _ in 0..2 {
        assert_eq!(
            pin!(sender.send(Port::PING)).poll(&mut context),
            Poll::Ready(Ok(()))
        );
        assert!(relay.as_mut().poll(&mut context).is_pending());
        assert_eq!(pin!(local.drain()).poll(&mut context), Poll::Ready(Ok(())));
        assert_eq!(pin!(sender.flush()).poll(&mut context), Poll::Ready(Ok(())));
        assert_eq!(local.driver().queued_bytes(), 0);
        assert!(local.driver().is_writable());
        source.receive(&"duplex:received".into());
    }

    assert_eq!(remote.end_details(), None);
    assert_eq!(source.steps(), "close message start post post");
    assert_eq!(
        target.steps(),
        "close message start duplex:received duplex:received"
    );

    // An attached peer relay withholds the next receipt until the reader consumes the batch.
    let (remote_relay, peer) = Port::spawn_relay(&remote, Role::Provider);
    let (_sender, mut receiver) = peer.split();

    assert_eq!(
        pin!(sender.send(Port::PING)).poll(&mut context),
        Poll::Ready(Ok(()))
    );
    assert!(relay.as_mut().poll(&mut context).is_pending());

    let mut drain = pin!(local.drain());

    assert!(drain.as_mut().poll(&mut context).is_pending());
    assert!(
        pin!(sender.send(Port::PING))
            .poll(&mut context)
            .is_pending()
    );
    assert_eq!(
        pin!(receiver.receive()).poll(&mut context),
        Poll::Ready(Some(Port::PING.to_vec()))
    );
    assert!(pin!(remote_relay).poll(&mut context).is_pending());
    assert_eq!(drain.as_mut().poll(&mut context), Poll::Ready(Ok(())));
    assert_eq!(pin!(sender.flush()).poll(&mut context), Poll::Ready(Ok(())));
    assert_eq!(source.steps(), "close message start post post post");
}

#[test]
fn should_capture_close_during_message_replay() {
    let port = Port::create("message", &js_sys::Uint8Array::from(Port::PING), "");

    port.set_ack_response(&"close".into());

    let transport = port.open();

    assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert!(!port.has_listeners());
    assert_eq!(port.steps(), "close duplex:received message");
}

#[cfg(feature = "security")]
#[test]
fn should_authenticate_over_synchronous_ports() {
    let (initiator, responder) = Port::link_pair();
    let server = responder.authenticate(SecurityRole::Responder);
    let client = initiator.authenticate(SecurityRole::Initiator);
    let mut context = Context::from_waker(Waker::noop());

    for transport in [&client, &server] {
        assert_eq!(transport.end_details(), None);
        assert_eq!(transport.driver().queued_bytes(), 0);
        assert!(transport.driver().is_writable());
        assert_eq!(
            pin!(transport.drain()).poll(&mut context),
            Poll::Ready(Ok(()))
        );
    }

    assert_eq!(
        initiator.steps(),
        "close message start post duplex:received post"
    );
    assert_eq!(
        responder.steps(),
        "close message start post duplex:received duplex:received"
    );
}

#[test]
fn should_handle_close_during_registration_or_start() {
    for (phase, expected) in [("close", "close"), ("start", "close message start")] {
        let port = Port::create(phase, &JsValue::UNDEFINED, "");
        let transport = port.open();

        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(!port.has_listeners());
        drop(transport);
        assert_eq!(port.steps(), expected);
    }
}

#[test]
fn should_preserve_peer_reason_even_if_registration_throws() {
    for (phase, expected) in [
        ("message", "close message"),
        ("start", "close message start"),
    ] {
        let port = Port::create(phase, &Port::encode_disconnect(ErrorCode::Panic), phase);
        let transport = port.open();

        assert_eq!(
            transport.end_details(),
            Some(TransportEnd {
                reason: ErrorCode::Panic,
                failure: None,
            })
        );
        assert!(!port.has_listeners());
        drop(transport);
        assert_eq!(port.steps(), expected);
    }
}

#[test]
fn should_acknowledge_synchronous_data_once() {
    let ping = js_sys::Uint8Array::from(Port::PING);

    for (phase, expected) in [
        ("message", "close duplex:received message start"),
        ("start", "close message duplex:received start"),
    ] {
        let port = Port::create(phase, &ping, "");
        let transport = port.open();

        assert_eq!(transport.end_reason(), None);
        assert!(transport.driver().is_writable());
        assert_eq!(port.steps(), expected);
    }
}

#[test]
fn should_handle_peer_disconnect_during_startup_acknowledgement() {
    let port = Port::create("start", &js_sys::Uint8Array::from(Port::PING), "");

    port.set_ack_response(&Port::encode_disconnect(ErrorCode::Overload));

    let transport = port.open();

    assert_eq!(transport.end_reason(), Some(ErrorCode::Overload));
    assert!(!port.has_listeners());
    assert_eq!(port.steps(), "close message duplex:received start");
}

#[test]
fn should_report_a_failed_transfer_after_start() {
    let port = Port::create("", &JsValue::UNDEFINED, "post");
    let transport = port.open();
    let mut context = Context::from_waker(Waker::noop());
    let (relay, peer) = Port::spawn_relay(&transport, Role::Client);
    let (mut sender, _receiver) = peer.split();

    assert_eq!(
        pin!(sender.send(Port::PING)).poll(&mut context),
        Poll::Ready(Ok(()))
    );

    let mut relay = pin!(relay);
    let _ = relay.as_mut().poll(&mut context);
    let _ = pin!(transport.drain()).poll(&mut context);

    assert_eq!(
        transport.end_details(),
        Some(TransportEnd {
            reason: ErrorCode::ConnectionLoss,
            failure: Some(FailureCategory::Write),
        })
    );
    assert_eq!(transport.driver().queued_bytes(), 0);
    assert!(!port.has_listeners());
    assert_eq!(port.steps(), "close message start post duplex:disconnected");
}

#[test]
fn should_detach_and_notify_once_on_startup_failure() {
    for (failure, steps) in [
        ("close", "close"),
        ("message", "close message"),
        ("start", "close message start"),
    ] {
        let port = Port::create("", &JsValue::UNDEFINED, failure);
        let transport = port.open();

        // Listener registration and start precede any record read or write.
        assert_eq!(
            transport.end_details(),
            Some(TransportEnd {
                reason: ErrorCode::ConnectionLoss,
                failure: None,
            })
        );
        assert!(!port.has_listeners());
        drop(transport);
        assert_eq!(port.steps(), format!("{steps} duplex:disconnected"));
    }
}

#[cfg(feature = "security")]
#[test]
fn should_authenticate_a_handshake_replayed_during_start() {
    let initiator = Port::create("", &JsValue::UNDEFINED, "");
    let client = initiator.authenticate(SecurityRole::Initiator);

    assert_eq!(initiator.steps(), "close message start post");

    let responder = Port::create("start", &initiator.batch(), "");
    let server = responder.authenticate(SecurityRole::Responder);

    assert_eq!(
        responder.steps(),
        "close message duplex:received start post"
    );

    let ack = JsValue::from_str("duplex:received");

    initiator.receive(&ack);
    initiator.receive(&responder.batch());
    responder.receive(&ack);
    responder.receive(&initiator.batch());
    initiator.receive(&ack);
    assert_eq!(
        initiator.steps(),
        "close message start post post duplex:received"
    );
    assert_eq!(
        responder.steps(),
        "close message duplex:received start post duplex:received"
    );
    for transport in [client, server] {
        assert_eq!(transport.end_details(), None);
        assert!(transport.driver().is_writable());
    }
}

#[cfg(feature = "security")]
#[test]
fn should_skip_registration_after_security_failure() {
    let port = Port::create("", &JsValue::UNDEFINED, "");
    let transport = port.open_secure(
        Security::new(SecurityRole::Initiator)
            .with_entropy(|_| Err(duplex_transport::EntropyUnavailable)),
    );

    assert_eq!(transport.end_reason(), Some(ErrorCode::Insecure));
    assert_eq!(port.steps(), "duplex:disconnected");
}

#[cfg(feature = "security")]
#[test]
fn should_skip_first_post_after_peer_disconnect_during_registration() {
    let port = Port::create("message", &Port::encode_disconnect(ErrorCode::Overload), "");
    let transport = port.open_secure(Security::new(SecurityRole::Initiator));

    assert_eq!(transport.end_reason(), Some(ErrorCode::Overload));
    assert!(!port.has_listeners());
    assert_eq!(port.steps(), "close message");
}

#[cfg(feature = "security")]
#[test]
fn should_distinguish_first_post_failure_from_peer_disconnect() {
    for (response, reason, failure) in [
        (
            JsValue::UNDEFINED,
            ErrorCode::ConnectionLoss,
            Some(FailureCategory::Write),
        ),
        (
            "duplex:received".into(),
            ErrorCode::ConnectionLoss,
            Some(FailureCategory::Write),
        ),
        (
            Port::encode_disconnect(ErrorCode::Panic),
            ErrorCode::Panic,
            None,
        ),
    ] {
        let port = Port::create("post", &response, "post");
        let transport = port.open_secure(Security::new(SecurityRole::Initiator));

        assert_eq!(
            transport.end_details(),
            Some(TransportEnd { reason, failure })
        );
        assert_eq!(transport.driver().queued_bytes(), 0);
        assert!(!port.has_listeners());
    }
}

#[test]
fn should_declare_write_failure_reporting() {
    const {
        assert!(PostMessageDriver::<ClientWorker>::REPORTS_WRITE_FAILURES);
    }
}
