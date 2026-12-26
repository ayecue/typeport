use duplex_client_driver_http::{ByteStream, EventStream, HttpDriver, HttpOptions, LongPoll};
use duplex_core::ErrorCode;
use duplex_transport::{Driver, Submission, Transport};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::support::Fixture;

#[cfg(feature = "security")]
#[test]
fn should_exchange_records_after_transport_security_starts() {
    use duplex_channel::ChannelOptions;
    use duplex_provider_driver_http::{HttpOptions as ServerOptions, HttpServer};
    use duplex_test_support::fixtures::Adder;
    use duplex_test_support::fixtures::calculator_client::{Add, User};
    use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
    use duplex_transport::{Security, SecurityRole, TransportOptions};

    Fixture::run(async {
        let server = HttpServer::<ByteStream>::bind_with_security(
            "127.0.0.1:0",
            ServerOptions::default(),
            TransportOptions::default(),
            || Security::new(SecurityRole::Responder),
            |t| {
                let mut provider = duplex_provider::Provider::<Calculator, _>::new(
                    t,
                    ChannelOptions::without_health_checks(),
                );

                Adder.attach(&mut provider);

                provider.listen()
            },
        )
        .await
        .unwrap();
        let options = HttpOptions::new(format!("http://{}/duplex", server.local_addr()));
        let owner = Transport::prepare_with_security(
            HttpDriver::<ByteStream>::new(options).unwrap(),
            Security::new(SecurityRole::Initiator),
            TransportOptions::default(),
        );
        let user = duplex_client::Client::<User, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .connect()
        .unwrap();
        let _transport = owner.start().unwrap();

        assert_eq!(user.send(&Add { a: 12, b: 30 }).unwrap().await, Ok(42));
    });
}

#[test]
fn should_exchange_messages_over_long_poll() {
    Fixture::run(Fixture::check_mode::<LongPoll>());
}

#[test]
fn should_exchange_messages_over_event_stream() {
    Fixture::run(Fixture::check_mode::<EventStream>());
}

#[test]
fn should_exchange_messages_over_binary_stream() {
    Fixture::run(Fixture::check_mode::<ByteStream>());
}

#[test]
fn should_acknowledge_polled_records_while_a_post_waits_for_reads_to_resume() {
    Fixture::run(Fixture::check_acknowledgements::<LongPoll>());
}

#[test]
fn should_acknowledge_events_while_a_post_waits_for_reads_to_resume() {
    Fixture::run(Fixture::check_acknowledgements::<EventStream>());
}

#[test]
fn should_acknowledge_binary_records_while_a_post_waits_for_reads_to_resume() {
    Fixture::run(Fixture::check_acknowledgements::<ByteStream>());
}

#[test]
fn should_validate_certificate_trust_and_host_independently() {
    Fixture::run(async {
        Fixture::check_tls("127.0.0.1", true, true).await;
        Fixture::check_tls("127.0.0.1", false, false).await;
        Fixture::check_tls("localhost", true, false).await;
    });
}

#[test]
fn should_cancel_a_pending_post_without_storing_a_second_submission() {
    Fixture::run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/duplex", listener.local_addr().unwrap());
        let transport = Fixture::start::<LongPoll>(HttpOptions::new(url));
        let (mut socket, _) = listener.accept().await.unwrap();

        Fixture::read_post(&mut socket).await;
        assert!(matches!(
            transport.driver().submit(vec![43].into(), 2),
            Submission::Failed(ErrorCode::Overload)
        ));
        assert_eq!(transport.driver().queued_bytes(), 2);
        drop(transport);

        let mut bytes = Vec::new();

        assert_eq!(socket.read_to_end(&mut bytes).await.unwrap(), 0);
    });
}

#[test]
fn should_fail_without_retrying_an_interrupted_post() {
    Fixture::run(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/duplex", listener.local_addr().unwrap());
        let transport = Fixture::start::<LongPoll>(HttpOptions::new(url));
        let (mut socket, _) = listener.accept().await.unwrap();

        Fixture::read_post(&mut socket).await;
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Type: application/octet-stream\r\nduplex-transport: 0123456789abcdef0123456789abcdef\r\n\r\n\x02\x01").await.unwrap();
        drop(socket);
        assert_eq!(
            Fixture::wait_for_end(&transport).await,
            ErrorCode::ConnectionLoss
        );
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), listener.accept())
                .await
                .is_err()
        );
    });
}

#[test]
fn should_fail_on_a_partial_record_even_when_http_ends_cleanly() {
    Fixture::run(async {
        let (transport, _listener, mut socket) = Fixture::start_stream::<ByteStream>().await;

        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nContent-Type: application/octet-stream\r\n\r\n\x00\x02\x01").await.unwrap();
        assert_eq!(
            Fixture::wait_for_end(&transport).await,
            ErrorCode::MalformedMessage
        );
    });
}

#[test]
fn should_finish_a_stream_that_delivered_only_heartbeats() {
    Fixture::run(async {
        let (transport, _listener, mut socket) = Fixture::start_stream::<EventStream>().await;

        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 17\r\nContent-Type: text/event-stream\r\n\r\n: open\n\n: alive\n\n").await.unwrap();
        assert_eq!(
            Fixture::wait_for_end(&transport).await,
            ErrorCode::ConnectionLoss
        );
    });
}

#[test]
fn should_finish_a_binary_stream_without_content() {
    Fixture::run(async {
        let (transport, _listener, mut socket) = Fixture::start_stream::<ByteStream>().await;

        socket
            .write_all(b"HTTP/1.1 204 No Content\r\n\r\n")
            .await
            .unwrap();
        assert_eq!(
            Fixture::wait_for_end(&transport).await,
            ErrorCode::ConnectionLoss
        );
    });
}

#[test]
fn should_finish_an_event_stream_that_only_repeats_a_record() {
    Fixture::run(Fixture::check_duplicate_stream::<EventStream>(
        "text/event-stream",
        b"id: 1\ndata: LA==\n\n",
    ));
}

#[test]
fn should_finish_a_binary_stream_that_only_repeats_a_record() {
    Fixture::run(Fixture::check_duplicate_stream::<ByteStream>(
        "application/octet-stream",
        &[2, 1, 44],
    ));
}

#[test]
fn should_refuse_oversized_posts_before_io() {
    Fixture::run(async {
        let mut options = HttpOptions::new("http://127.0.0.1/duplex");

        options.max_post_bytes = 2;

        let transport = Transport::prepare(
            HttpDriver::<LongPoll>::new(options).unwrap(),
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();
        let driver = transport.driver();

        assert!(matches!(
            driver.submit(vec![1, 2].into(), 1),
            Submission::Failed(ErrorCode::Overload)
        ));
        assert_eq!(driver.queued_bytes(), 0);
    });
}

#[test]
fn should_validate_the_destination_during_setup() {
    for url in [
        "",
        "/duplex",
        "ws://localhost",
        "https://user@example.com",
        "http://localhost:90000",
        "http://localhost/path#fragment",
    ] {
        assert!(
            HttpDriver::<LongPoll>::new(HttpOptions::new(url)).is_err(),
            "{url}"
        );
    }
}
