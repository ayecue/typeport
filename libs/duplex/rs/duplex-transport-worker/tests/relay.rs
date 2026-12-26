use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client_driver_worker::ClientWorker;
use duplex_core::ErrorCode;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::TokioScheduler;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, TransportOptions};
use tokio::task;
use tokio::time::timeout;

use crate::support::local::{LocalPair, RELAY_TIMEOUT};

#[test]
fn should_serve_a_provider_behind_a_relay() {
    LocalRuntime::run(async {
        let (client, host) = LocalPair::start(TokioScheduler::new());
        let mut worker = None;
        let relay = task::spawn_local(duplex_relay::Relay::spawn::<Calculator>(&host, |port| {
            worker = Some(ProviderWorker::prepare_port(
                port,
                TransportOptions::default(),
            ));
        }));
        let worker = worker.unwrap();
        let _calculator = LocalPair::listen(worker.transport());
        let user = LocalPair::connect(&client);
        let sum = user.send(&calculator_client::Add { a: 20, b: 22 }).unwrap();

        // The relay forwards the request to the port before the worker reads.
        for _ in 0..10 {
            task::yield_now().await;
        }

        let worker = worker.start().unwrap();

        assert_eq!(timeout(RELAY_TIMEOUT, sum).await.unwrap(), Ok(42));

        drop(client);
        drop(user);
        timeout(RELAY_TIMEOUT, relay).await.unwrap().unwrap();
        timeout(RELAY_TIMEOUT, async {
            while worker.end_reason().is_none() {
                task::yield_now().await;
            }
        })
        .await
        .unwrap();
    });
}

#[test]
fn should_connect_a_client_behind_a_relay() {
    LocalRuntime::run(async {
        let (host, provider) = LocalPair::start(TokioScheduler::new());
        let _calculator = LocalPair::listen(&provider);
        let mut worker = None;
        let _relay = task::spawn_local(duplex_relay::Relay::spawn::<User>(&host, |port| {
            worker = Some(ClientWorker::prepare_port(
                port,
                TransportOptions::default(),
            ));
        }));
        let worker = worker.unwrap();
        let user = LocalPair::connect(worker.transport());
        let _worker = worker.start().unwrap();
        let sum = user.send(&calculator_client::Add { a: 1, b: 2 }).unwrap();

        assert_eq!(timeout(RELAY_TIMEOUT, sum).await.unwrap(), Ok(3));
    });
}

#[test]
fn should_release_the_port_when_dropped_before_its_start() {
    LocalRuntime::run(async {
        let (_client, host) = LocalPair::start(TokioScheduler::new());
        let mut worker = None;
        let relay = duplex_relay::Relay::spawn::<Calculator>(&host, |port| {
            worker = Some(ProviderWorker::prepare_port(
                port,
                TransportOptions::default(),
            ));
        });
        let worker = worker.unwrap();
        let retained = worker.transport().clone();
        let relay = task::spawn_local(relay);

        task::yield_now().await;
        drop(worker);
        assert_eq!(retained.end_reason(), Some(ErrorCode::ClosedChannel));
        timeout(RELAY_TIMEOUT, relay).await.unwrap().unwrap();
    });
}

#[test]
fn should_release_a_port_with_an_unacknowledged_batch() {
    LocalRuntime::run(async {
        let (host, _peer) = LocalPair::start(TokioScheduler::new());
        let mut worker = None;
        let relay = duplex_relay::Relay::spawn::<User>(&host, |port| {
            worker = Some(ClientWorker::prepare_port(
                port,
                TransportOptions::default(),
            ));
        });
        let worker = worker.unwrap().start().unwrap();
        let weak = worker.downgrade();
        let channel =
            duplex_client::Client::<User, _>::new(&worker, ChannelOptions::without_health_checks())
                .connect()
                .unwrap();

        // Keep the receiver unpolled so the batch cannot be acknowledged before drop.
        timeout(RELAY_TIMEOUT, async {
            while worker.driver().queued_bytes() == 0 {
                task::yield_now().await;
            }
        })
        .await
        .unwrap();
        task::yield_now().await;
        assert!(worker.driver().queued_bytes() > 0);
        drop(channel);
        drop(worker);
        assert!(weak.upgrade().is_none());
        timeout(RELAY_TIMEOUT, relay).await.unwrap();
    });
}

#[test]
fn should_deliver_a_final_close_after_the_transport_ends() {
    LocalRuntime::run(async {
        let (client, host) = LocalPair::start(TokioScheduler::new());
        let mut worker = None;
        let _relay = task::spawn_local(duplex_relay::Relay::spawn::<Calculator>(&host, |port| {
            worker = Some(ProviderWorker::prepare_port(
                port,
                TransportOptions::default(),
            ));
        }));
        let worker = worker.unwrap();
        let _calculator = LocalPair::listen(worker.transport());
        let worker = worker.start().unwrap();
        let user = LocalPair::connect(&client);
        let reasons = Rc::new(RefCell::new(Vec::new()));
        let events = Rc::clone(&reasons);

        user.subscribe_close(move |end| events.borrow_mut().push(end.reason()));
        timeout(RELAY_TIMEOUT, async {
            while user.connection().is_none() || worker.driver().queued_bytes() > 0 {
                task::yield_now().await;
            }
        })
        .await
        .unwrap();

        worker.close_all(ErrorCode::Denial);
        assert!(worker.driver().queued_bytes() > 0);
        worker.downgrade().handle_disconnect();
        timeout(RELAY_TIMEOUT, async {
            while reasons.borrow().is_empty() {
                task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(reasons.borrow().first(), Some(&ErrorCode::Denial));
    });
}
