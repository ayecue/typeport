use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Role};
use duplex_relay::Relay;
use duplex_test_support::fixtures::calculator_provider;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{
    ClientProviderPair, Driver, FailureCategory, StartError, Submission, TransportEnd,
    TransportOptions,
};
use duplex_transport_websocket::{MessageLimits, WebSocketConnection, WebSocketDriver};
use futures_util::{SinkExt, StreamExt, stream};
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::{Bytes, Message};

use crate::support::roles::{TestClientRole, TestProviderRole};
use crate::support::sink::{FailingSink, GatedSink};
use crate::support::socket::{DEADLINE, SocketFixture};

#[test]
fn should_classify_websocket_send_errors() {
    LocalRuntime::run(async {
        let limits = MessageLimits::default();
        let config = limits.create_websocket_config().write_buffer_size(0);
        let immediate = SocketFixture::create_configured_pair(1024, config).await;
        let buffered = SocketFixture::create_pair(1024, limits).await;
        let full =
            SocketFixture::create_configured_pair(1024, config.max_write_buffer_size(1)).await;
        let (mut blocked, blocked_peer) = SocketFixture::create_configured_pair(1, config).await;
        let (mut closed, mut peer) = SocketFixture::create_configured_pair(1024, config).await;

        // The frame exceeds the pipe capacity, so poll_ready must flush it before the next write.
        blocked
            .feed(Message::Binary(vec![1, 2].into()))
            .await
            .unwrap();
        peer.close(None).await.unwrap();
        assert!(matches!(closed.next().await, Some(Ok(Message::Close(_)))));

        for ((stream, peer), reason, failure) in [
            (
                immediate,
                ErrorCode::ConnectionLoss,
                Some(FailureCategory::Write),
            ),
            (
                buffered,
                ErrorCode::ConnectionLoss,
                Some(FailureCategory::Flush),
            ),
            (
                (blocked, blocked_peer),
                ErrorCode::ConnectionLoss,
                Some(FailureCategory::Flush),
            ),
            (full, ErrorCode::Overload, None),
            ((closed, peer), ErrorCode::ConnectionLoss, None),
        ] {
            let prepared = WebSocketConnection::from_stream(stream, limits)
                .prepare(TestProviderRole, TransportOptions::default());
            let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
                prepared.transport(),
                ChannelOptions::without_health_checks(),
            )
            .listen()
            .unwrap();
            let transport = prepared.start().unwrap();

            // Only the writer should observe the broken pipe.
            transport.driver().pause();
            drop(peer);
            assert_eq!(
                timeout(DEADLINE, channel.close_event()).await.unwrap(),
                reason
            );
            assert_eq!(
                transport.end_details(),
                Some(TransportEnd { reason, failure })
            );
            assert_eq!(transport.driver().queued_bytes(), 0);
        }
    });
}

#[test]
fn should_distinguish_write_errors_from_closed_sinks_overload_and_flush_errors() {
    LocalRuntime::run(async {
        for (writer, limit, failure) in [
            (FailingSink::Closed, 0, None),
            (FailingSink::Closed, usize::MAX, None),
            (FailingSink::Write, usize::MAX, Some(FailureCategory::Write)),
            (FailingSink::Flush, usize::MAX, Some(FailureCategory::Flush)),
        ] {
            let connection = WebSocketConnection::from_parts::<()>(
                stream::pending(),
                writer,
                MessageLimits::default().with_max_pending_bytes(limit),
            );
            let prepared = connection.prepare(TestProviderRole, TransportOptions::default());
            let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
                prepared.transport(),
                ChannelOptions::without_health_checks(),
            )
            .listen()
            .unwrap();
            let transport = prepared.transport().clone();
            let start_error = prepared.start().err();
            let reason = if limit == 0 {
                ErrorCode::Overload
            } else {
                ErrorCode::ConnectionLoss
            };

            // Startup submits the first batch, so only an immediate refusal fails it.
            assert_eq!(start_error, (limit == 0).then_some(StartError(reason)));
            assert_eq!(channel.close_event().await, reason);
            assert_eq!(transport.end_details().unwrap().failure, failure);
            assert_eq!(transport.driver().queued_bytes(), 0);
        }
    });
}

#[test]
fn should_keep_prepared_transport_inert_until_start_and_revoke_on_early_drop() {
    LocalRuntime::run(async {
        let sink = GatedSink::default();
        let connection = WebSocketConnection::from_parts::<()>(
            stream::pending(),
            sink.clone(),
            MessageLimits::default(),
        );
        let prepared = connection.prepare(TestProviderRole, TransportOptions::default());
        let disconnect = prepared.transport().driver().await_disconnect();
        let channel = duplex_provider::Provider::<calculator_provider::Calculator, _>::new(
            prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        tokio::task::yield_now().await;
        assert!(!prepared.transport().driver().is_writable());
        assert_eq!(sink.sent_count(), 0);
        assert_eq!(channel.close_reason(), None);

        drop(prepared);

        assert_eq!(channel.close_event().await, ErrorCode::ClosedChannel);
        disconnect.await;
        assert_eq!(sink.sent_count(), 0);
    });
}

#[test]
fn should_refuse_second_in_flight_submission_with_overload_without_queueing() {
    LocalRuntime::run(async {
        let sink = GatedSink::default();
        let connection = WebSocketConnection::from_parts::<()>(
            stream::pending(),
            sink.clone(),
            MessageLimits::default(),
        );
        let prepared = connection.prepare(TestProviderRole, TransportOptions::default());
        let transport = prepared.start().unwrap();
        let driver = transport.driver();

        assert!(driver.is_writable());
        assert!(matches!(
            driver.submit(vec![1, 2, 3].into(), 1),
            Submission::Pending
        ));
        assert_eq!(driver.queued_bytes(), 3);
        assert!(!driver.is_writable());
        assert!(driver.notifies_capacity());

        // Refused sends must never be queued internally.
        assert!(matches!(
            driver.submit(vec![4, 5].into(), 2),
            Submission::Failure(ErrorCode::Overload)
        ));
        assert_eq!(driver.queued_bytes(), 3);

        // Double start on an already-started driver must fail cleanly.
        assert_eq!(
            driver.start(transport.downgrade()),
            Err(StartError(ErrorCode::ClosedChannel))
        );

        sink.release();
        while !driver.is_writable() {
            tokio::task::yield_now().await;
        }

        assert_eq!(driver.queued_bytes(), 0);
        assert_eq!(sink.sent_count(), 1);
    });
}

#[test]
fn should_reject_oversized_inbound_batch_with_overload() {
    LocalRuntime::run(async {
        let (tx, mut rx) = mpsc::unbounded_channel::<Result<Bytes, ()>>();
        let reader = stream::poll_fn(move |cx| rx.poll_recv(cx));
        let connection = WebSocketConnection::from_parts(
            reader,
            GatedSink::default(),
            MessageLimits::new(4, 1024),
        );
        let prepared = connection.prepare(TestProviderRole, TransportOptions::default());
        let transport = prepared.start().unwrap();
        let disconnect = transport.driver().await_disconnect();

        tx.send(Ok(Bytes::from_static(b"12345"))).unwrap();
        disconnect.await;

        let end_details = transport.end_details().expect("transport ended");

        assert_eq!(end_details.reason, ErrorCode::Overload);
        assert_eq!(end_details.failure, Some(FailureCategory::Framing));
    });
}

#[test]
fn should_pause_source_reads_when_relay_port_is_blocked() {
    use std::cell::RefCell;

    use duplex_core::{Peer, Protocol};
    use duplex_test_support::fixtures::calculator_client;
    use futures_util::sink;

    LocalRuntime::run(async {
        // Pair an in-memory bidirectional WebSocket channel between a client and a relayed peer.
        let (c2s_tx, mut c2s_rx) = mpsc::unbounded_channel::<Result<Bytes, ()>>();
        let (s2c_tx, mut s2c_rx) = mpsc::unbounded_channel::<Result<Bytes, ()>>();

        let polled = Rc::new(Cell::new(0usize));
        let polled_reader = Rc::clone(&polled);
        let server_reader = stream::poll_fn(move |cx| {
            let result = c2s_rx.poll_recv(cx);

            if result.is_ready() {
                polled_reader.set(polled_reader.get() + 1);
            }

            result
        });
        let server_writer = sink::unfold(s2c_tx, |tx, bytes: Bytes| async move {
            let _ = tx.send(Ok(bytes));

            Ok::<_, ()>(tx)
        });
        let client_reader = stream::poll_fn(move |cx| s2c_rx.poll_recv(cx));
        let client_writer = sink::unfold(c2s_tx.clone(), |tx, bytes: Bytes| async move {
            let _ = tx.send(Ok(bytes));

            Ok::<_, ()>(tx)
        });

        let server_connection =
            WebSocketConnection::from_parts(server_reader, server_writer, MessageLimits::default());
        let client_connection =
            WebSocketConnection::from_parts(client_reader, client_writer, MessageLimits::default());

        let server_prepared = WebSocketDriver::prepare(
            ClientProviderPair::new(TestClientRole, TestProviderRole),
            server_connection,
            TransportOptions::default(),
        );
        let client_prepared =
            client_connection.prepare(TestClientRole, TransportOptions::default());

        let port_slot = Rc::new(RefCell::new(None));
        let port_capture = Rc::clone(&port_slot);
        let relay = Relay::try_spawn_channel(
            server_prepared.transport(),
            <<calculator_client::User as Peer>::Protocol as Protocol>::CHANNEL_ID,
            Role::Provider,
            move |port| {
                *port_capture.borrow_mut() = Some(port);
            },
        )
        .expect("tracked driver supports relay");

        let _client_channel = duplex_client::Client::<calculator_client::User, _>::new(
            client_prepared.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();

        let server_transport = server_prepared.start().unwrap();
        let _client_transport = client_prepared.start().unwrap();
        let relay_task = tokio::task::spawn_local(relay);

        // Wait for the client's initial Open batch to reach the relay's port (leaving port full).
        for _ in 0..20 {
            if polled.get() >= 1 {
                break;
            }

            tokio::task::yield_now().await;
        }

        assert_eq!(polled.get(), 1);

        // Deliver a second batch while the relay port is still unconsumed; reads must stay paused.
        c2s_tx.send(Ok(Bytes::from_static(&[1, 2, 3]))).unwrap();
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }

        assert_eq!(polled.get(), 1);

        // Consuming the port batch must resume source reads via ReadGate.
        let port = port_slot.borrow_mut().take().expect("relay port captured");
        let (_port_tx, mut port_rx) = port.split();
        let received = port_rx.receive().await.expect("first batch from client");

        assert_ne!(received.len(), 0);

        for _ in 0..20 {
            if polled.get() >= 2 {
                break;
            }

            tokio::task::yield_now().await;
        }

        assert_eq!(polled.get(), 2);

        drop(c2s_tx);
        drop(server_transport);
        relay_task.abort();
    });
}
