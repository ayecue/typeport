use std::time::Duration;

use duplex_core::ErrorCode;
use duplex_transport::{Driver, StartError, Submission, TransportOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use typecast_binary::LengthEnvelope;
use typecast_stream::{OutboundRecord, RecordStream};

use crate::test_support::{ClientRoles, FrameSupport, RuntimeSupport};
use crate::{StreamDriver, StreamOptions};

#[test]
fn should_frame_writes_complete_them_and_stop_submissions_after_end() {
    RuntimeSupport::run_local(async {
        let (stream_io, mut peer_io) = tokio::io::duplex(4096);
        let (stream_read, stream_write) = tokio::io::split(stream_io);
        let prepared = StreamDriver::prepare(
            ClientRoles,
            stream_read,
            stream_write,
            TransportOptions::default(),
        );
        let transport = prepared.start().expect("stream transport starts");
        let driver = transport.driver();

        assert!(driver.is_writable());
        assert!(!driver.notifies_capacity());
        assert_eq!(driver.queued_bytes(), 0);

        let second_start = driver.start(transport.downgrade());

        assert!(matches!(
            second_start,
            Err(StartError(code)) if code == ErrorCode::ClosedChannel
        ));

        let payload = FrameSupport::ping_batch();
        let mut expected = OutboundRecord::from(payload.clone());

        RecordStream::<LengthEnvelope>::enclose(&mut expected);

        let expected_bytes = expected.into_vec();

        let first = driver.submit(OutboundRecord::from(payload), 1);

        assert!(matches!(first, Submission::Pending));
        assert!(driver.queued_bytes() > 0);
        assert!(!driver.is_writable());
        assert!(driver.notifies_capacity());

        let blocked = driver.submit(OutboundRecord::from(&[1_u8, 2][..]), 2);

        assert!(matches!(blocked, Submission::Failure(ErrorCode::Overload)));
        assert_eq!(transport.end_reason(), None);

        let mut received = vec![0_u8; expected_bytes.len()];

        tokio::time::timeout(Duration::from_secs(2), peer_io.read_exact(&mut received))
            .await
            .expect("writer writes within timeout")
            .expect("peer reads framed bytes");
        assert_eq!(received, expected_bytes);

        tokio::time::timeout(Duration::from_secs(2), transport.drain())
            .await
            .expect("transport drains within timeout")
            .expect("transport drains cleanly");
        assert_eq!(driver.queued_bytes(), 0);
        assert!(driver.is_writable());

        let disconnect = driver.await_disconnect();

        peer_io.shutdown().await.expect("peer closes write half");
        tokio::time::timeout(Duration::from_secs(2), disconnect)
            .await
            .expect("disconnect event resolves after peer EOF");

        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
        assert!(!driver.is_writable());
        assert_eq!(driver.queued_bytes(), 0);
        assert!(matches!(
            driver.submit(OutboundRecord::from(&[1_u8][..]), 3),
            Submission::Failure(ErrorCode::ClosedChannel)
        ));
    });
}

#[test]
fn should_classify_partial_frame_eof_as_framing_failure() {
    RuntimeSupport::run_local(async {
        let (stream_io, mut peer_io) = tokio::io::duplex(4096);
        let (stream_read, stream_write) = tokio::io::split(stream_io);
        let prepared = StreamDriver::prepare(
            ClientRoles,
            stream_read,
            stream_write,
            StreamOptions::default(),
        );
        let transport = prepared.start().expect("stream transport starts");

        peer_io
            .write_all(&[5, 1, 2])
            .await
            .expect("partial frame writes");
        peer_io.shutdown().await.expect("peer closes write half");

        tokio::time::timeout(
            Duration::from_secs(2),
            transport.driver().await_disconnect(),
        )
        .await
        .expect("disconnect event resolves after truncated EOF");

        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(
            transport.end_details().and_then(|end| end.failure),
            Some(duplex_transport::FailureCategory::Framing)
        );
        assert!(matches!(
            transport
                .driver()
                .submit(OutboundRecord::from(&[1_u8][..]), 9),
            Submission::Failure(ErrorCode::ClosedChannel)
        ));
    });
}

#[test]
fn should_fail_reading_when_length_header_exceeds_max_header_bytes() {
    RuntimeSupport::run_local(async {
        let (stream_io, mut peer_io) = tokio::io::duplex(4096);
        let (stream_read, stream_write) = tokio::io::split(stream_io);
        let prepared = StreamDriver::prepare(
            ClientRoles,
            stream_read,
            stream_write,
            StreamOptions::default(),
        );
        let transport = prepared.start().expect("stream transport starts");

        peer_io
            .write_all(&[0xf0, 0x00, 0x00, 0x00, 0x01])
            .await
            .expect("overlong header writes");
        peer_io.flush().await.expect("peer flushes bytes");

        tokio::time::timeout(
            Duration::from_secs(2),
            transport.driver().await_disconnect(),
        )
        .await
        .expect("disconnect event resolves after header framing error");

        assert_eq!(transport.end_reason(), Some(ErrorCode::ConnectionLoss));
        assert_eq!(
            transport.end_details().and_then(|end| end.failure),
            Some(duplex_transport::FailureCategory::Framing)
        );
        assert!(!transport.driver().is_writable());
    });
}

#[cfg(feature = "tcp")]
#[test]
fn should_prepare_tcp_driver_from_accepted_socket() {
    RuntimeSupport::run_local(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("tcp listener binds");
        let address = listener.local_addr().expect("listener has address");

        let (accepted, connected) =
            tokio::join!(listener.accept(), tokio::net::TcpStream::connect(address));
        let (accepted_stream, _) = accepted.expect("tcp accepts");
        let client_stream = connected.expect("tcp connects");

        let prepared =
            StreamDriver::prepare_tcp(ClientRoles, accepted_stream, TransportOptions::default())
                .expect("tcp driver prepares");
        let transport = prepared.transport().clone();

        assert_eq!(transport.driver().transport_name(), "tcp");
        drop(prepared);
        assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));
        drop(client_stream);
    });
}
