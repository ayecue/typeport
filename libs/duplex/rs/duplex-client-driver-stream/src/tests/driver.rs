#[path = "support/driver.rs"]
mod support;

use std::io::ErrorKind;
use std::time::Duration;

use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_transport::{Driver, DriverCapabilities, TransportOptions};
use support::RuntimeSupport;

use crate::{ClientStream, StreamDriver};

#[test]
fn should_expose_client_role_and_stream_family_on_prepared_driver() {
    assert_eq!(
        <ClientStream as DriverCapabilities>::CAPABILITIES,
        Capabilities::CLIENT
    );
    assert!(
        StreamDriver::<ClientStream>::CAPABILITIES.supports(Role::Client, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ClientStream>::CAPABILITIES.supports(Role::Provider, Capabilities::NONE)
    );

    let (reader, writer) = tokio::io::duplex(1024);
    let prepared = ClientStream::prepare(reader, writer, TransportOptions::default());
    let transport = prepared.transport().clone();

    assert_eq!(transport.driver().transport_name(), "stream");
    assert!(!transport.driver().is_writable());
    assert_eq!(transport.end_reason(), None);

    drop(prepared);
    assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
    assert!(!transport.driver().notifies_capacity());
}

#[test]
fn should_connect_over_tcp_and_end_after_peer_closes() {
    RuntimeSupport::run_local(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener binds");
        let address = listener.local_addr().expect("listener address");

        let (prepared, accepted) = tokio::join!(
            ClientStream::connect(address, TransportOptions::default()),
            listener.accept()
        );
        let prepared = prepared.expect("client tcp connects");
        let (accepted_stream, _) = accepted.expect("listener accepts");

        assert_eq!(prepared.transport().driver().transport_name(), "tcp");

        let transport = prepared.start().expect("tcp stream transport starts");

        assert!(transport.driver().is_writable());

        let disconnect = transport.driver().await_disconnect();

        drop(accepted_stream);
        tokio::time::timeout(Duration::from_secs(2), disconnect)
            .await
            .expect("client transport ends after server close");
        assert!(transport.end_reason().is_some());
        assert!(!transport.driver().is_writable());
    });
}

#[test]
fn should_return_connection_refused_when_connecting_to_unbound_port() {
    RuntimeSupport::run_local(async {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("temporary bind");
        let address = listener.local_addr().expect("temporary address");

        drop(listener);

        let result = ClientStream::connect(address, TransportOptions::default()).await;

        assert!(result.is_err());

        let error = result.err().expect("error present");

        assert_eq!(error.kind(), ErrorKind::ConnectionRefused);
    });
}

#[test]
fn should_prepare_connected_tcp_stream_without_starting_tasks() {
    RuntimeSupport::run_local(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener binds");
        let address = listener.local_addr().expect("listener address");
        let (stream, accepted) =
            tokio::join!(tokio::net::TcpStream::connect(address), listener.accept());
        let stream = stream.expect("client tcp stream");
        let _accepted = accepted.expect("accepted side").0;

        let prepared = ClientStream::prepare_tcp(stream, TransportOptions::default())
            .expect("prepare_tcp succeeds");
        let transport = prepared.transport().clone();

        assert_eq!(transport.driver().transport_name(), "tcp");
        assert!(!transport.driver().is_writable());

        drop(prepared);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
    });
}

#[cfg(feature = "stdio")]
#[test]
fn should_prepare_stdio_driver_with_stdio_name_before_start() {
    RuntimeSupport::run_local(async {
        let prepared = ClientStream::prepare_stdio(TransportOptions::default());
        let transport = prepared.transport().clone();

        assert_eq!(transport.driver().transport_name(), "stdio");
        assert!(!transport.driver().is_writable());
        assert_eq!(transport.end_reason(), None);

        drop(prepared);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
    });
}
