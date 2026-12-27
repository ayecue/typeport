use std::io::{Read, Write};
use std::net::TcpStream as StdTcpStream;
use std::sync::Arc;
use std::time::Duration;

use duplex_tokio::WorkerPool;

use crate::test_support::{Probe, ServerHarness};

#[test]
fn should_serve_tcp_payloads_across_connections_and_close_listener_on_drop() {
    let pool = Arc::new(WorkerPool::start(2).expect("worker pool starts"));
    let listener = ServerHarness::bind_std();

    let (done_tx, done_rx) = std::sync::mpsc::channel::<u32>();
    let serve = move |stream: tokio::net::TcpStream| {
        let done_tx = done_tx.clone();

        async move {
            let exchange = async {
                let mut input = [0_u8; 4];

                ServerHarness::read_exact(&stream, &mut input).await?;

                let value = u32::from_le_bytes(input).wrapping_mul(3);

                ServerHarness::write_all(&stream, &value.to_le_bytes()).await?;

                Ok::<u32, std::io::Error>(value)
            };

            if let Ok(Ok(value)) = tokio::time::timeout(Duration::from_secs(2), exchange).await {
                let _ = done_tx.send(value);
            }
        }
    };

    let (address, stop_tx, handle) = ServerHarness::start(pool, listener, serve);
    let mut clients = Vec::new();

    for value in 1_u32..=4 {
        let mut client = StdTcpStream::connect(address).expect("client connects");

        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("client read timeout");
        client
            .write_all(&value.to_le_bytes())
            .expect("client writes request");
        clients.push((value.wrapping_mul(3), client));
    }

    for (expected, mut client) in clients {
        let mut output = [0_u8; 4];

        client
            .read_exact(&mut output)
            .expect("client reads response");
        assert_eq!(u32::from_le_bytes(output), expected);
    }

    let mut completed: Vec<u32> = Vec::new();

    for _ in 0..4 {
        completed.push(
            done_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("serve finishes"),
        );
    }

    completed.sort_unstable();
    assert_eq!(completed, vec![3, 6, 9, 12]);

    stop_tx.send(()).expect("stop signal sends");
    handle.join().expect("server thread joins cleanly");

    let refused = StdTcpStream::connect_timeout(&address, Duration::from_secs(2));

    assert!(refused.is_err());
}

#[test]
fn should_cancel_active_connection_futures_when_serve_future_is_dropped() {
    let pool = Arc::new(WorkerPool::start(2).expect("worker pool starts"));
    let listener = ServerHarness::bind_std();

    let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
    let (dropped_tx, dropped_rx) = std::sync::mpsc::channel::<()>();
    let serve = move |_stream: tokio::net::TcpStream| {
        let started = started_tx.clone();
        let dropped = dropped_tx.clone();

        async move {
            let _probe = Probe::create(&started, dropped);

            std::future::pending::<()>().await;
        }
    };

    let (address, stop_tx, handle) = ServerHarness::start(pool, listener, serve);
    let first_client = StdTcpStream::connect(address).expect("first client connects");
    let second_client = StdTcpStream::connect(address).expect("second client connects");

    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("first connection future starts");
    started_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("second connection future starts");
    assert!(dropped_rx.try_recv().is_err());

    stop_tx.send(()).expect("stop signal sends");
    handle.join().expect("server thread joins cleanly");

    dropped_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("first connection future drops on cancellation");
    dropped_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("second connection future drops on cancellation");

    drop(first_client);
    drop(second_client);
}
