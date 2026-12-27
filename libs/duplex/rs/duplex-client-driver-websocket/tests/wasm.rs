use std::pin::pin;
use std::task::{Context, Poll, Waker};

use duplex_client_driver_websocket::{
    BrowserConnector, ClientOptions, ClientWebSocketDriver, ConnectError, MessageLimits,
};
use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_relay::{Relay, RelayError};
use duplex_transport::{
    CompletionMode, Driver, Error, FailureCategory, StartError, Submission, TransportOptions,
};
use wasm_bindgen_test::wasm_bindgen_test;

use crate::support::socket::MockSocket;

#[wasm_bindgen_test]
fn should_expose_untracked_client_only_capabilities_in_wasm() {
    assert_eq!(
        ClientWebSocketDriver::CAPABILITIES,
        Capabilities::CLIENT.with(Capabilities::PERSISTENT)
    );
    assert_eq!(ClientWebSocketDriver::COMPLETION, CompletionMode::Untracked);

    const {
        assert!(!ClientWebSocketDriver::REPORTS_WRITE_FAILURES);
    }
}

#[wasm_bindgen_test]
fn should_validate_urls_and_stay_inert_until_start_in_wasm() {
    MockSocket::install_global_constructor();

    assert!(matches!(
        BrowserConnector::prepare(
            "http://example.test/duplex",
            &ClientOptions::default(),
            TransportOptions::default(),
        ),
        Err(ConnectError::UnsupportedScheme(_))
    ));
    assert_eq!(MockSocket::created_count(), 0);

    let prepared = BrowserConnector::prepare(
        "wss://example.test/duplex",
        &ClientOptions::default(),
        TransportOptions::default(),
    )
    .expect("valid wss URL");

    // Preparing must not instantiate WebSocket yet.
    assert_eq!(MockSocket::created_count(), 0);

    // Dropping an unstarted prepared transport never opens a socket.
    drop(prepared);
    assert_eq!(MockSocket::created_count(), 0);

    let prepared = BrowserConnector::prepare(
        "wss://example.test/duplex",
        &ClientOptions::default(),
        TransportOptions::default(),
    )
    .expect("valid wss URL");
    let transport = prepared.start().expect("start should create WebSocket");

    assert_eq!(MockSocket::created_count(), 1);

    let socket = MockSocket::last_created();

    assert_eq!(socket.binary_type(), "arraybuffer");
    assert!(socket.has_listeners());
    assert!(!transport.driver().is_writable());
    assert!(transport.driver().notifies_capacity());

    socket.open();
    assert!(transport.driver().is_writable());
    assert!(!transport.driver().notifies_capacity());

    drop(transport);
    assert!(!socket.has_listeners());
    assert_eq!(socket.closed_code(), 1000);
}

#[wasm_bindgen_test]
fn should_enforce_buffered_amount_overload_and_reject_relay_and_drain_in_wasm() {
    let socket = MockSocket::create(1);
    let prepared = BrowserConnector::adopt_socket(
        socket.clone().into(),
        MessageLimits::new(16, 8),
        TransportOptions::default(),
    );

    assert!(!socket.has_listeners());
    assert!(matches!(
        Relay::try_spawn_channel(prepared.transport(), 1, Role::Client, |_| {}),
        Err(RelayError::UntrackedDriver)
    ));

    let transport = prepared.start().expect("start open socket");
    let mut context = Context::from_waker(Waker::noop());

    assert_eq!(
        pin!(transport.drain()).poll(&mut context),
        Poll::Ready(Err(Error::Rejection(ErrorCode::UnhandledMessage)))
    );

    assert!(matches!(
        transport.driver().submit(vec![1, 2, 3, 4].into(), 1),
        Submission::Untracked
    ));
    assert_eq!(socket.sent_count(), 1);

    socket.set_buffered_amount(6);
    assert_eq!(transport.driver().queued_bytes(), 6);
    assert!(matches!(
        transport.driver().submit(vec![1, 2, 3].into(), 2),
        Submission::Failure(ErrorCode::Overload)
    ));
    assert_eq!(socket.sent_count(), 1);
}

#[wasm_bindgen_test]
fn should_ignore_text_reject_oversized_binary_and_detach_on_close_in_wasm() {
    let socket = MockSocket::create(1);
    let prepared = BrowserConnector::adopt_socket(
        socket.clone().into(),
        MessageLimits::new(4, 1024),
        TransportOptions::default(),
    );
    let transport = prepared.start().expect("start open socket");

    // Non-binary messages are ignored.
    socket.deliver_text("hello");
    assert_eq!(transport.end_details(), None);

    // Oversized binary messages fail the transport with Overload / Framing.
    socket.deliver_binary(&[1, 2, 3, 4, 5]);

    let end_details = transport
        .end_details()
        .expect("oversized batch ends transport");

    assert_eq!(end_details.reason, ErrorCode::Overload);
    assert_eq!(end_details.failure, Some(FailureCategory::Framing));
    assert!(!socket.has_listeners());

    // Clean close leaves failure as None.
    let socket2 = MockSocket::create(1);
    let transport2 = BrowserConnector::adopt_socket(
        socket2.clone().into(),
        MessageLimits::default(),
        TransportOptions::default(),
    )
    .start()
    .unwrap();

    socket2.close_clean();
    assert_eq!(
        transport2.end_details().unwrap().reason,
        ErrorCode::ConnectionLoss
    );
    assert_eq!(transport2.end_details().unwrap().failure, None);
    assert!(!socket2.has_listeners());

    // Already-closed adopted socket fails start without attaching listeners.
    let closed_socket = MockSocket::create(3);
    let result = BrowserConnector::adopt_socket(
        closed_socket.clone().into(),
        MessageLimits::default(),
        TransportOptions::default(),
    )
    .start();

    assert_eq!(result.err(), Some(StartError(ErrorCode::ConnectionLoss)));
    assert!(!closed_socket.has_listeners());
}
