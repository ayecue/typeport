use std::cell::Cell;
use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_relay::Relay;
use duplex_test_support::fixtures::calculator_client::{Add, Log};
use duplex_test_support::fixtures::calculator_provider::{self, Calculator};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, TransportOptions};
use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::support::pressure::DEADLINE;
use crate::support::stream::StreamFixture;
use crate::support::worker::{ClientRelay, LOG_BYTES, ProviderThread, WorkerFixture};

#[test]
fn should_propagate_relay_shutdown_during_a_write() {
    LocalRuntime::run(async {
        let (local, remote) = StreamFixture::create_transports();
        let ClientRelay { user, worker, task } = ClientRelay::start(&local);
        let _provider = WorkerFixture::listen(&remote);
        let sum = user.send(&Add { a: 1, b: 2 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(3));
        user.send(&Log {
            text: "x".repeat(LOG_BYTES).into(),
        })
        .unwrap();
        assert!(worker.driver().queued_bytes() > 0);
        local.close_all(ErrorCode::Denial);
        assert_eq!(
            timeout(DEADLINE, user.close_event()).await.unwrap(),
            ErrorCode::Denial
        );
        timeout(DEADLINE, task).await.unwrap().unwrap();
    });
}

#[test]
fn should_flush_fragments_before_worker_shutdown() {
    LocalRuntime::run(async {
        let (local, remote) = StreamFixture::create_transports();
        let ClientRelay { user, worker, task } = ClientRelay::start(&local);
        let provider = WorkerFixture::listen(&remote);
        let received = Rc::new(Cell::new(0));
        let size = Rc::clone(&received);

        provider.subscribe::<calculator_provider::Log>(move |log, _| size.set(log.text.len()));

        let (closed, reason) = oneshot::channel();
        let closed = Cell::new(Some(closed));

        provider.subscribe_close(move |event| {
            if let Some(sender) = closed.take() {
                sender.send((event.reason(), received.get())).unwrap();
            }
        });

        let sum = user.send(&Add { a: 1, b: 2 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(3));
        user.send(&Log {
            text: "x".repeat(LOG_BYTES).into(),
        })
        .unwrap();
        user.close(ErrorCode::Denial);
        drop(user);
        timeout(DEADLINE, worker.drain()).await.unwrap().unwrap();
        drop(worker);
        timeout(DEADLINE, task).await.unwrap().unwrap();
        assert_eq!(
            timeout(DEADLINE, reason).await.unwrap().unwrap(),
            (ErrorCode::Denial, LOG_BYTES)
        );
    });
}

#[test]
fn should_serve_from_a_channel_spawned_onto_another_thread() {
    LocalRuntime::run(async {
        let (near, far) = StreamFixture::create_transports();
        let user = WorkerFixture::connect(&near);
        let provider = ProviderThread::spawn(&far);
        let sum = user.send(&Add { a: 2, b: 3 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(5));

        drop(far);

        let (reason, _) = provider.join().await;

        assert_eq!(reason, ErrorCode::ConnectionLoss);
    });
}

#[test]
fn should_close_a_spawned_channel_for_both_peers_with_the_transports_reason() {
    LocalRuntime::run(async {
        let (near, far) = StreamFixture::create_transports();
        let user = WorkerFixture::connect(&near);
        let provider = ProviderThread::spawn(&far);
        let sum = user.send(&Add { a: 2, b: 3 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(5));

        far.close_all(ErrorCode::Denial);
        assert_eq!(
            timeout(DEADLINE, user.close_event()).await.unwrap(),
            ErrorCode::Denial
        );

        let (_, ends) = provider.join().await;

        assert_eq!(ends.first(), Some(&ErrorCode::Denial));
    });
}

#[test]
fn should_release_a_provider_port_with_an_unacknowledged_batch() {
    LocalRuntime::run(async {
        let (client, host) = StreamFixture::create_transports();
        let mut worker = None;
        let relay = Relay::spawn::<Calculator>(&host, |port| {
            worker = Some(ProviderWorker::prepare_port(port, TransportOptions::new()));
        });
        let worker = worker.unwrap();
        let provider = WorkerFixture::listen(worker.transport());
        let worker = worker.start().unwrap();
        let weak = worker.downgrade();
        let _user = WorkerFixture::connect(&client);

        timeout(DEADLINE, async {
            while worker.driver().queued_bytes() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        tokio::task::yield_now().await;
        assert!(worker.driver().queued_bytes() > 0);
        drop(provider);
        drop(worker);
        assert!(weak.upgrade().is_none());
        timeout(DEADLINE, relay).await.unwrap();
    });
}
