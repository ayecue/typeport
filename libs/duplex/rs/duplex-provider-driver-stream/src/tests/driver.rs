use std::time::Duration;

use duplex_core::{Capabilities, ErrorCode, Role, Side};
use duplex_transport::{Driver, DriverCapabilities, RoleAttachment};

use crate::connection::Connection;
use crate::{ProviderStream, StreamDriver, StreamOptions};

#[test]
fn should_attach_provider_side_and_stream_family_with_provider_capabilities() {
    assert_eq!(
        <<ProviderStream as RoleAttachment>::Side as Side>::ROLE,
        Role::Provider
    );
    assert_eq!(ProviderStream::CAPABILITIES, Capabilities::PROVIDER);
    assert!(
        StreamDriver::<ProviderStream>::CAPABILITIES
            .supports(Role::Provider, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ProviderStream>::CAPABILITIES
            .supports(Role::Client, Capabilities::PERSISTENT)
    );
}

#[test]
fn should_end_unstarted_transport_without_starting_when_configure_fails() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime builds");

    runtime.block_on(async {
        let (stream, _peer) = tokio::io::duplex(1024);
        let (reader, writer) = tokio::io::split(stream);
        let owner = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let transport = owner.transport().clone();
        let calls = std::cell::Cell::new(0_u32);

        Connection::serve(owner, |_| {
            calls.set(calls.get() + 1);

            Err::<(), ()>(())
        })
        .await;

        assert_eq!(calls.get(), 1);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
        assert!(!transport.driver().is_writable());
    });
}

#[test]
fn should_start_transport_when_configure_succeeds_and_finish_on_disconnect() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime builds");

    tokio::task::LocalSet::new().block_on(&runtime, async {
        let (our_end, peer_end) = tokio::io::duplex(1024);
        let (reader, writer) = tokio::io::split(our_end);
        let owner = ProviderStream::prepare(reader, writer, StreamOptions::default());
        let transport = owner.transport().clone();

        tokio::task::spawn_local(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(peer_end);
        });

        tokio::time::timeout(
            Duration::from_secs(2),
            Connection::serve(owner, |_| Ok::<(), ()>(())),
        )
        .await
        .expect("serve finishes after peer closes");

        assert!(transport.end_reason().is_some());
        assert!(!transport.driver().is_writable());
    });
}
