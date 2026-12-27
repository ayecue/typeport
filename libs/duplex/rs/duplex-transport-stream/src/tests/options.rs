use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_transport::{Driver, Submission, TransportOptions};
use typecast_stream::OutboundRecord;

use crate::test_support::{ClientRoles, ProviderRoles};
use crate::{StreamDriver, StreamOptions};

#[test]
fn should_prepare_named_stream_drivers_with_role_capabilities() {
    let (reader_a, writer_a) = tokio::io::duplex(256);
    let (reader_b, writer_b) = tokio::io::duplex(256);

    let prepared =
        StreamDriver::prepare(ClientRoles, reader_a, writer_a, TransportOptions::default());

    assert_eq!(prepared.transport().driver().transport_name(), "stream");
    assert!(
        StreamDriver::<ClientRoles>::CAPABILITIES.supports(Role::Client, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ClientRoles>::CAPABILITIES.supports(Role::Provider, Capabilities::NONE)
    );

    let named = StreamDriver::prepare_with_name(
        ProviderRoles,
        "custom-stream",
        reader_b,
        writer_b,
        StreamOptions::default(),
    );

    assert_eq!(named.transport().driver().transport_name(), "custom-stream");
    assert!(
        StreamDriver::<ProviderRoles>::CAPABILITIES
            .supports(Role::Provider, Capabilities::PERSISTENT)
    );
    assert!(
        !StreamDriver::<ProviderRoles>::CAPABILITIES.supports(Role::Client, Capabilities::NONE)
    );

    drop(named);
}

#[test]
fn should_fail_submissions_before_start_and_end_unstarted_drop() {
    let (reader, writer) = tokio::io::duplex(256);
    let prepared = StreamDriver::prepare(ClientRoles, reader, writer, StreamOptions::default());
    let transport = prepared.transport().clone();

    assert_eq!(transport.driver().queued_bytes(), 0);
    assert!(!transport.driver().is_writable());
    assert!(!transport.driver().notifies_capacity());
    assert!(matches!(
        transport
            .driver()
            .submit(OutboundRecord::from(&[1_u8, 2, 3][..]), 1),
        Submission::Failure(ErrorCode::ClosedChannel)
    ));
    assert_eq!(transport.end_reason(), None);

    drop(prepared);
    assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
    assert!(matches!(
        transport
            .driver()
            .submit(OutboundRecord::from(&[4_u8][..]), 2),
        Submission::Failure(ErrorCode::ClosedChannel)
    ));
}
