#![cfg(not(target_arch = "wasm32"))]

use std::borrow::Cow;
use std::hint::black_box;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_worker::{ClientWorker, MemoryPair};
use duplex_provider::Provider;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::TokioScheduler;
use duplex_test_support::drivers::TestSecurity;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, Log, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_transport::{Security, TransportOptions};
use duplex_transport_worker::TransportSetup;
use tokio::task::LocalSet;

fn create_security(signed: bool) -> (Security, Security) {
    (
        TestSecurity::client_noise(signed),
        TestSecurity::provider_noise(signed),
    )
}

fn benchmark_security(criterion: &mut Criterion) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let local = LocalSet::new();

    criterion.bench_function("security/noise handshake", |bench| {
        bench.iter(|| {
            local.block_on(&runtime, async {
                let (client_sec, server_sec) = create_security(false);
                let (client_prepared, provider_prepared) =
                    MemoryPair::new(TokioScheduler::default(), ClientWorker, ProviderWorker)
                        .prepare(
                            TransportSetup::new(TransportOptions::default())
                                .with_security(client_sec),
                            TransportSetup::new(TransportOptions::default())
                                .with_security(server_sec),
                        );
                let mut provider = Provider::<Calculator, _>::new(
                    provider_prepared.transport(),
                    ChannelOptions::without_health_checks(),
                );

                Adder.attach(&mut provider);

                let _calc = provider.listen();
                let user = Client::<User, _>::new(
                    client_prepared.transport(),
                    ChannelOptions::without_health_checks(),
                )
                .connect()
                .unwrap();
                let _pt = provider_prepared.start().unwrap();
                let _ct = client_prepared.start().unwrap();
                let sum = user.send(&Add { a: 1, b: 2 }).unwrap().await.unwrap();

                assert_eq!(black_box(sum), 3);
            });
        });
    });

    for size in [32_usize, 1024, 65_536] {
        let mut group = criterion.benchmark_group(format!("security/{size} bytes"));
        let note = "a".repeat(size);

        group.throughput(Throughput::Bytes(size as u64));

        for (label, signed) in [("authenticated session", false), ("signed batches", true)] {
            let (_calc, _pt, _ct, user) = local.block_on(&runtime, async {
                let (client_sec, server_sec) = create_security(signed);
                let (client_prepared, provider_prepared) =
                    MemoryPair::new(TokioScheduler::default(), ClientWorker, ProviderWorker)
                        .prepare(
                            TransportSetup::new(TransportOptions::default())
                                .with_security(client_sec),
                            TransportSetup::new(TransportOptions::default())
                                .with_security(server_sec),
                        );
                let mut provider = Provider::<Calculator, _>::new(
                    provider_prepared.transport(),
                    ChannelOptions::without_health_checks(),
                );

                Adder.attach(&mut provider);

                let calc = provider.listen();
                let user = Client::<User, _>::new(
                    client_prepared.transport(),
                    ChannelOptions::without_health_checks(),
                )
                .connect()
                .unwrap();
                let pt = provider_prepared.start().unwrap();
                let ct = client_prepared.start().unwrap();
                let sum = user.send(&Add { a: 1, b: 2 }).unwrap().await.unwrap();

                assert_eq!(sum, 3);

                (calc, pt, ct, user)
            });

            group.bench_function(label, |bench| {
                bench.iter(|| {
                    local.block_on(&runtime, async {
                        user.send(&Log {
                            text: Cow::Borrowed(&note),
                        })
                        .unwrap();

                        let sum = user.send(&Add { a: 1, b: 2 }).unwrap().await.unwrap();

                        assert_eq!(black_box(sum), 3);
                    });
                });
            });
        }
    }
}

criterion_group!(security, benchmark_security);
criterion_main!(security);
