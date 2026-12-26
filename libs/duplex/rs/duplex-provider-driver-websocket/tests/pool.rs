use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_provider::Provider;
use duplex_provider_driver_websocket::{ProviderOptions, WebSocketServer};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::local::LocalRuntime;
use duplex_tokio::WorkerPool;
use futures_util::StreamExt;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::StatusCode;

use crate::support::client::{DEADLINE, RawWebSocketClient};
use crate::support::drop_tracker::DropTracker;

#[test]
fn should_retain_local_handles_on_their_workers_until_each_connection_ends() {
    LocalRuntime::run(async {
        let pool = WorkerPool::start(2).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (thread_sender, mut threads) = mpsc::unbounded_channel();
        let (drop_sender, mut drops) = mpsc::unbounded_channel();
        let server = tokio::spawn(async move {
            WebSocketServer::serve_tcp(
                &pool,
                listener,
                ProviderOptions::default(),
                move |transport| {
                    let channel = Provider::<Calculator, _>::new(
                        transport,
                        ChannelOptions::without_health_checks(),
                    )
                    .listen()?;

                    thread_sender.send(thread::current().id()).unwrap();

                    Ok::<_, duplex_provider::ListenError>((
                        channel,
                        DropTracker::new(drop_sender.clone()),
                    ))
                },
            )
            .await;
        });
        let mut first = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();
        let mut second = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();

        assert!(first.next().await.unwrap().unwrap().is_binary());
        assert!(second.next().await.unwrap().unwrap().is_binary());
        assert_eq!(
            HashSet::from([threads.recv().await, threads.recv().await]).len(),
            2
        );
        assert!(drops.try_recv().is_err());

        first.close(None).await.unwrap();
        timeout(DEADLINE, drops.recv()).await.unwrap().unwrap();
        assert!(drops.try_recv().is_err());

        server.abort();
        timeout(DEADLINE, drops.recv()).await.unwrap().unwrap();
    });
}

#[test]
fn should_refuse_only_the_connection_whose_factory_fails() {
    LocalRuntime::run(async {
        let pool = WorkerPool::start(1).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (reason_sender, mut reasons) = mpsc::unbounded_channel();
        let is_rejecting = Arc::new(AtomicBool::new(true));
        let server = tokio::spawn(async move {
            WebSocketServer::serve_tcp(
                &pool,
                listener,
                ProviderOptions::default(),
                move |transport| {
                    let channel = Provider::<Calculator, _>::new(
                        transport,
                        ChannelOptions::without_health_checks(),
                    )
                    .listen()
                    .unwrap();
                    let reason_sender = reason_sender.clone();

                    channel.subscribe_close(move |end| reason_sender.send(end.reason()).unwrap());

                    if is_rejecting.swap(false, Ordering::Relaxed) {
                        Err(())
                    } else {
                        Ok(channel)
                    }
                },
            )
            .await;
        });
        let mut rejected = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();

        assert!(!matches!(
            rejected.next().await,
            Some(Ok(Message::Binary(_)))
        ));
        assert_eq!(
            timeout(DEADLINE, reasons.recv()).await.unwrap(),
            Some(ErrorCode::ClosedChannel)
        );

        let mut accepted = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();

        assert!(accepted.next().await.unwrap().unwrap().is_binary());
        server.abort();
        assert_eq!(
            timeout(DEADLINE, reasons.recv()).await.unwrap(),
            Some(ErrorCode::ClosedChannel)
        );
    });
}

#[test]
fn should_share_the_connection_limit_between_workers() {
    LocalRuntime::run(async {
        let pool = WorkerPool::start(2).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            WebSocketServer::serve_tcp(
                &pool,
                listener,
                ProviderOptions::default().with_max_connections(1),
                |_| Ok::<_, ()>(()),
            )
            .await;
        });
        let _first = RawWebSocketClient::connect(address, "/duplex", None)
            .await
            .unwrap();
        let second = RawWebSocketClient::connect(address, "/duplex", None).await;

        assert_eq!(
            RawWebSocketClient::refusal_status(second),
            Some(StatusCode::SERVICE_UNAVAILABLE)
        );
        server.abort();
    });
}
