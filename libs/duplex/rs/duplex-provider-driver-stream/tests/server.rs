use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_stream::ClientStream;
use duplex_core::ErrorCode;
use duplex_provider::Provider;
use duplex_provider_driver_stream::{Acceptor, ProviderStream, Server, StreamOptions};
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use duplex_tokio::WorkerPool;
use duplex_transport::Driver;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::support::pressure::DEADLINE;

#[test]
fn should_retain_local_channels_on_the_selected_workers_until_shutdown() {
    LocalRuntime::run(async {
        let pool = WorkerPool::start(2).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (report, mut reports) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            Server::serve_tcp(&pool, listener, move |transport| {
                assert_eq!(transport.driver().transport_name(), "tcp");
                assert!(!transport.driver().is_writable());

                let mut provider = Provider::<Calculator, _>::new(
                    transport,
                    ChannelOptions::without_health_checks(),
                );

                Adder.attach(&mut provider);
                report.send(thread::current().id()).unwrap();

                provider.listen()
            })
            .await;
        });

        let mut threads = HashSet::new();
        let mut users = Vec::new();

        for a in 0..4 {
            let owner = ClientStream::connect(address, StreamOptions::default())
                .await
                .unwrap();
            let user =
                Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks())
                    .connect()
                    .unwrap();
            let transport = owner.start().unwrap();

            assert_eq!(transport.driver().transport_name(), "tcp");

            let sum = user.send(&Add { a, b: 1 }).unwrap();

            assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(a + 1));
            threads.insert(reports.recv().await.unwrap());
            users.push(user);
        }

        assert_eq!(threads.len(), 2);
        assert!(!threads.contains(&thread::current().id()));
        task.abort();
        for user in users {
            assert_eq!(
                timeout(DEADLINE, user.close_event()).await.unwrap(),
                ErrorCode::ConnectionLoss
            );
        }
    });
}

#[test]
fn should_revoke_factory_clones_on_partial_failure_and_listener_cancellation() {
    LocalRuntime::run(async {
        let pool = Arc::new(WorkerPool::start(1).unwrap());
        let workers = Arc::clone(&pool);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (report, mut reports) = mpsc::unbounded_channel();
        let reject = Arc::new(AtomicBool::new(true));
        let task = tokio::spawn(async move {
            Server::serve_tcp(&workers, listener, move |transport| {
                let calculator = Provider::<Calculator, _>::new(
                    transport,
                    ChannelOptions::without_health_checks(),
                )
                .listen()
                .unwrap();
                let retained = transport.clone();
                let report = report.clone();

                tokio::task::spawn_local(async move {
                    retained.driver().disconnect_event().await;
                    report.send(retained.end_reason()).unwrap();
                });

                if reject.swap(false, Ordering::Relaxed) {
                    Err(())
                } else {
                    Ok(calculator)
                }
            })
            .await;
        });
        let _first = TcpStream::connect(address).await.unwrap();

        assert_eq!(
            timeout(DEADLINE, reports.recv()).await.unwrap(),
            Some(Some(ErrorCode::ClosedChannel))
        );

        let owner = ClientStream::connect(address, StreamOptions::default())
            .await
            .unwrap();
        let user =
            Client::<User, _>::new(owner.transport(), ChannelOptions::without_health_checks())
                .connect()
                .unwrap();

        owner.start().unwrap();
        timeout(DEADLINE, async {
            while user.connection().is_none() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        task.abort();
        assert_eq!(
            timeout(DEADLINE, reports.recv()).await.unwrap(),
            Some(Some(ErrorCode::ClosedChannel))
        );
        assert_eq!(pool.thread_count(), 1);
    });
}

#[test]
fn should_adopt_an_accepted_socket_as_a_client() {
    LocalRuntime::run(async {
        let acceptor = Acceptor::new(TcpListener::bind("127.0.0.1:0").await.unwrap());
        let dialed = TcpStream::connect(acceptor.local_addr().unwrap())
            .await
            .unwrap();
        let (accepted, _) = acceptor.accept().await;
        let client = ClientStream::prepare_tcp(accepted, StreamOptions::default()).unwrap();
        let provider = ProviderStream::prepare_tcp(dialed, StreamOptions::default()).unwrap();
        let options = ChannelOptions::without_health_checks();
        let user = Client::<User, _>::new(client.transport(), options.clone())
            .connect()
            .unwrap();
        let mut calculator = Provider::<Calculator, _>::new(provider.transport(), options);

        Adder.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();

        provider.start().unwrap();
        client.start().unwrap();

        let sum = user.send(&Add { a: 2, b: 3 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(5));
    });
}
