use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_provider_driver_http::{ByteStream, EventStream, HttpOptions, HttpServer, LongPoll};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::local::LocalRuntime;
use tokio::time::timeout;

use crate::support::Peer;

#[test]
fn should_abort_failed_configuration_and_release_the_session_slot() {
    LocalRuntime::run(async {
        let saved = Rc::new(RefCell::new(None));
        let handle = Rc::clone(&saved);
        let attempts = Rc::new(Cell::new(0));
        let count = Rc::clone(&attempts);
        let options = HttpOptions {
            max_transports: 1,
            ..HttpOptions::default()
        };
        let server = HttpServer::<ByteStream>::bind("127.0.0.1:0", options, move |transport| {
            count.update(|n| n + 1);

            let channel = duplex_provider::Provider::<Calculator, _>::new(
                transport,
                ChannelOptions::without_health_checks(),
            )
            .listen()
            .unwrap();

            handle.replace(Some(transport.clone()));

            Err::<(), _>(channel)
        })
        .await
        .unwrap();
        let peer = Peer(server.local_addr());

        for _ in 0..2 {
            let response = timeout(Duration::from_secs(2), peer.post(&[1, 42]))
                .await
                .unwrap();

            assert!(response.starts_with("http/1.1 503"));
            assert!(!response.contains("duplex-transport:"));
            assert_eq!(
                saved.take().unwrap().end_reason(),
                Some(ErrorCode::ClosedChannel)
            );
        }

        assert_eq!(attempts.get(), 2);
    });
}

#[test]
fn should_enforce_body_and_session_limits_and_expose_the_identifier() {
    LocalRuntime::run(async {
        let options = HttpOptions {
            max_transports: 1,
            max_body: 4,
            allow_origin: Some("*".to_owned()),
            ..HttpOptions::default()
        };
        let server = HttpServer::<ByteStream>::bind("127.0.0.1:0", options, |_| Ok::<_, ()>(()))
            .await
            .unwrap();
        let peer = Peer(server.local_addr());

        timeout(Duration::from_secs(2), async {
            let preflight = peer.request("OPTIONS", "/duplex", "", &[]).await;

            assert!(preflight.contains(
                "access-control-allow-headers: duplex-transport, duplex-received, content-type"
            ));
            assert!(
                peer.request("GET", "/unknown", "", &[])
                    .await
                    .starts_with("http/1.1 404")
            );
            assert!(
                peer.request(
                    "GET",
                    "/duplex/stream",
                    "duplex-transport: invalid\r\n",
                    &[]
                )
                .await
                .starts_with("http/1.1 400")
            );
            assert!(
                peer.request(
                    "GET",
                    "/duplex/stream",
                    "duplex-transport: 0123456789abcdef0123456789abcdef\r\n",
                    &[]
                )
                .await
                .starts_with("http/1.1 404")
            );
            assert!(peer.post(&[]).await.starts_with("http/1.1 400"));
            assert!(peer.post(&[2, 1]).await.starts_with("http/1.1 400"));
            assert!(peer.post(&[0; 5]).await.starts_with("http/1.1 413"));

            let accepted = peer.post(&[1, 42]).await;

            assert!(accepted.starts_with("http/1.1 204"), "{accepted}");
            assert!(accepted.contains("cache-control: no-store"));
            assert!(accepted.contains("access-control-expose-headers: duplex-transport"));

            let id = accepted
                .lines()
                .find_map(|line| line.strip_prefix("duplex-transport: "))
                .unwrap();

            assert!(duplex_transport_http::TransportId::parse(id.as_bytes()).is_some());
            assert!(peer.post(&[1, 42]).await.starts_with("http/1.1 503"));
        })
        .await
        .unwrap();
    });
}

#[test]
fn should_serve_long_poll_timeout_and_event_stream_headers() {
    LocalRuntime::run(async {
        let lp_options = HttpOptions {
            poll_timeout: Duration::from_millis(50),
            ..HttpOptions::default()
        };
        let lp_server =
            HttpServer::<LongPoll>::bind("127.0.0.1:0", lp_options, |_| Ok::<_, ()>(()))
                .await
                .unwrap();
        let lp_peer = Peer(lp_server.local_addr());

        timeout(Duration::from_secs(2), async {
            let created = lp_peer.post(&[1, 7]).await;

            assert!(created.starts_with("http/1.1 204"), "{created}");

            let id = created
                .lines()
                .find_map(|line| line.strip_prefix("duplex-transport: "))
                .unwrap();
            let poll = lp_peer
                .request(
                    "GET",
                    "/duplex",
                    &format!("duplex-transport: {id}\r\n"),
                    &[],
                )
                .await;

            assert!(poll.starts_with("http/1.1 204"), "{poll}");
        })
        .await
        .unwrap();

        let es_server =
            HttpServer::<EventStream>::bind("127.0.0.1:0", HttpOptions::default(), |_| {
                Ok::<_, ()>(())
            })
            .await
            .unwrap();
        let es_peer = Peer(es_server.local_addr());

        timeout(Duration::from_secs(2), async {
            let bad = es_peer
                .request(
                    "GET",
                    "/duplex/events",
                    "duplex-transport: invalid\r\n",
                    &[],
                )
                .await;

            assert!(bad.starts_with("http/1.1 400"), "{bad}");
        })
        .await
        .unwrap();
    });
}

#[cfg(feature = "security")]
#[test]
fn should_bind_http_server_with_security_factory() {
    LocalRuntime::run(async {
        let server = HttpServer::<LongPoll>::bind_with_security(
            "127.0.0.1:0",
            HttpOptions::default(),
            duplex_transport::TransportOptions::default(),
            || duplex_transport::Security::new(duplex_transport::SecurityRole::Responder),
            |_| Ok::<_, ()>(()),
        )
        .await
        .unwrap();
        let peer = Peer(server.local_addr());

        timeout(Duration::from_secs(2), async {
            let response = peer.request("GET", "/unknown", "", &[]).await;

            assert!(response.starts_with("http/1.1 404"), "{response}");
        })
        .await
        .unwrap();
    });
}
