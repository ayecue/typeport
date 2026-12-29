use std::panic::{AssertUnwindSafe, catch_unwind};

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_stream::ClientStream;
use duplex_core::{Capabilities, ErrorCode};
use duplex_provider_driver_stream::{ProviderStream, StreamDriver, StreamOptions};
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{ClientProviderPair, Driver, FailureCategory, Submission, TransportOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;
use typecast_stream::OutboundRecord;

use crate::support::pressure::DEADLINE;
use crate::support::stream::SETTLE_DELAY;

#[test]
fn should_require_both_descriptors_for_mixed_permissions() {
    assert_eq!(
        StreamDriver::<ClientStream>::CAPABILITIES,
        Capabilities::CLIENT.with(Capabilities::PERSISTENT)
    );
    assert_eq!(
        StreamDriver::<ProviderStream>::CAPABILITIES,
        Capabilities::PROVIDER.with(Capabilities::PERSISTENT)
    );
    assert_eq!(
        StreamDriver::<ClientProviderPair<ClientStream, ProviderStream>>::CAPABILITIES,
        Capabilities::DUPLEX
    );
}

#[test]
fn should_leave_input_and_open_pending_until_start() {
    LocalRuntime::run(async {
        let (stream, mut peer) = tokio::io::duplex(64);
        let (reader, writer) = tokio::io::split(stream);
        let owner = ClientStream::prepare(reader, writer, StreamOptions::default());
        let user =
            Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks())
                .connect()
                .unwrap();

        assert!(timeout(SETTLE_DELAY, peer.read_u8()).await.is_err());
        assert_eq!(user.queued_bytes(), 0);

        let transport = owner.start().unwrap();

        assert!(transport.driver().start(transport.downgrade()).is_err());
        assert_ne!(timeout(DEADLINE, peer.read_u8()).await.unwrap().unwrap(), 0);
    });
}

#[test]
fn should_release_unstarted_pipes_even_with_retained_handles() {
    LocalRuntime::run(async {
        let (stream, mut peer) = tokio::io::duplex(64);
        let (reader, writer) = tokio::io::split(stream);
        let owner = StreamDriver::prepare_with_name(
            ClientStream,
            "stdio",
            reader,
            writer,
            TransportOptions::new(),
        );
        let clone = owner.transport().clone();

        assert_eq!(clone.driver().transport_name(), "stdio");
        peer.write_all(&[0x80]).await.unwrap();
        peer.shutdown().await.unwrap();
        assert!(
            timeout(SETTLE_DELAY, clone.driver().await_disconnect())
                .await
                .is_err()
        );
        drop(owner);
        assert_eq!(clone.end_reason(), Some(ErrorCode::ClosedChannel));
        assert_eq!(
            timeout(DEADLINE, peer.read(&mut [0]))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    });
}

#[test]
fn should_release_the_stream_when_task_setup_panics_outside_a_local_set() {
    let (stream, mut peer) = tokio::io::duplex(64);
    let (reader, writer) = tokio::io::split(stream);
    let owner = ClientStream::prepare(reader, writer, StreamOptions::default());
    let retained = owner.transport().clone();

    assert!(catch_unwind(AssertUnwindSafe(|| owner.start())).is_err());
    assert_eq!(retained.end_reason(), Some(ErrorCode::ClosedChannel));
    LocalRuntime::run(async {
        assert_eq!(
            timeout(DEADLINE, peer.read(&mut [0]))
                .await
                .unwrap()
                .unwrap(),
            0
        );
    });
}

#[test]
fn should_refuse_a_second_write_without_retaining_its_bytes() {
    LocalRuntime::run(async {
        let (reader, _input) = tokio::io::duplex(1);
        let (writer, mut output) = tokio::io::duplex(1);
        let transport = ProviderStream::prepare(reader, writer, StreamOptions::default())
            .start()
            .unwrap();
        let driver = transport.driver();

        assert!(matches!(
            driver.submit(OutboundRecord::from(vec![1, 2]), 1),
            Submission::Pending
        ));
        tokio::task::yield_now().await;
        assert!(matches!(
            driver.submit(OutboundRecord::from(vec![3]), 2),
            Submission::Failure(ErrorCode::Overload)
        ));
        assert_eq!(driver.queued_bytes(), 3);

        let mut record = [0; 3];

        timeout(DEADLINE, output.read_exact(&mut record))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(record, [2, 1, 2]);
        assert!(timeout(SETTLE_DELAY, output.read_u8()).await.is_err());
        assert_eq!(driver.queued_bytes(), 0);
    });
}

#[test]
fn should_report_a_truncated_length_prefix_as_framing_failure() {
    LocalRuntime::run(async {
        let transport =
            ProviderStream::prepare(&[0x80][..], tokio::io::sink(), StreamOptions::default())
                .start()
                .unwrap();

        timeout(DEADLINE, transport.driver().await_disconnect())
            .await
            .unwrap();
        assert_eq!(
            transport.end_details().unwrap().failure,
            Some(FailureCategory::Framing)
        );
    });
}
