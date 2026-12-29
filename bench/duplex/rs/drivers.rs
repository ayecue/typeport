#![cfg(not(target_arch = "wasm32"))]

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use duplex_channel::ChannelOptions;
use duplex_client::{Client, ClientChannel};
use duplex_client_driver_http::{
    ByteStream, DownstreamMode, EventStream, HttpDriver, HttpOptions, LongPoll,
};
use duplex_client_driver_stream::ClientStream;
use duplex_client_driver_websocket::{ClientOptions as WsClientOptions, WebSocketConnector};
use duplex_client_driver_worker::{ClientWorker, MemoryPair};
use duplex_provider::Provider;
use duplex_provider_driver_http::{HttpOptions as HttpServerOptions, HttpServer};
use duplex_provider_driver_stream::ProviderStream;
use duplex_provider_driver_websocket::{ProviderOptions as WsProviderOptions, WebSocketListener};
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::TokioScheduler;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::future::Executor;
use duplex_transport::{Driver, Transport, TransportOptions};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::LocalSet;

const ADD: Add = Add { a: 1, b: 2 };

async fn send_batch<D: Driver>(user: &ClientChannel<User, D>, count: usize) {
    if count == 1 {
        let sum = user.send(&ADD).unwrap().await.unwrap();

        assert_eq!(black_box(sum), 3);

        return;
    }

    let mut futures = Vec::with_capacity(count);

    for _ in 0..count {
        futures.push(user.send(&ADD).unwrap());
    }

    for future in futures {
        let sum = future.await.unwrap();

        assert_eq!(black_box(sum), 3);
    }
}

async fn connect_http<M: DownstreamMode + 'static>() -> (
    HttpServer<M>,
    Transport<HttpDriver<M>>,
    ClientChannel<User, HttpDriver<M>>,
) {
    let server = HttpServer::<M>::bind("127.0.0.1:0", HttpServerOptions::default(), |transport| {
        let mut provider =
            Provider::<Calculator, _>::new(transport, ChannelOptions::without_health_checks());

        Adder.attach(&mut provider);

        provider.listen()
    })
    .await
    .unwrap();
    let options = HttpOptions::new(format!("http://{}/duplex", server.local_addr()));
    let prepared = Transport::prepare(
        HttpDriver::<M>::new(options).unwrap(),
        TransportOptions::default(),
    );
    let user = Client::<User, _>::new(
        prepared.transport(),
        ChannelOptions::without_health_checks(),
    )
    .connect()
    .unwrap();
    let transport = prepared.start().unwrap();

    send_batch(&user, 1).await;

    (server, transport, user)
}

fn benchmark_drivers(criterion: &mut Criterion) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let local = LocalSet::new();

    // 1. In-memory synchronous test pair
    let (mem_user, _mem_calc, mem_queue) = Memory::configure_pair::<
        duplex_test_support::fixtures::calculator_provider::User,
        Calculator,
    >(|provider| {
        Adder.attach(provider);
    });

    mem_queue.seal();

    // 2. Worker local MemoryPair on TokioScheduler
    let (_w_calc, _w_pt, _w_ct, worker_user) = local.block_on(&runtime, async {
        let (client_prepared, provider_prepared) =
            MemoryPair::new(TokioScheduler::default(), ClientWorker, ProviderWorker)
                .prepare(TransportOptions::default(), TransportOptions::default());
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

        send_batch(&user, 1).await;

        (calc, pt, ct, user)
    });

    // 3. TCP stream driver
    let (_tcp_calc, _tcp_pt, _tcp_ct, tcp_user) = local.block_on(&runtime, async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (client_stream, accepted) = tokio::join!(TcpStream::connect(addr), listener.accept());
        let client_prepared =
            ClientStream::prepare_tcp(client_stream.unwrap(), TransportOptions::default()).unwrap();
        let provider_prepared =
            ProviderStream::prepare_tcp(accepted.unwrap().0, TransportOptions::default()).unwrap();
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

        send_batch(&user, 1).await;

        (calc, pt, ct, user)
    });

    // 4. WebSocket driver
    let (_ws_server, _ws_calc, _ws_pt, _ws_ct, ws_user) = local.block_on(&runtime, async {
        let mut server = WebSocketListener::bind("127.0.0.1:0", WsProviderOptions::default())
            .await
            .unwrap();
        let url = format!("ws://{}/duplex", server.local_addr());
        let client_options = WsClientOptions::default();
        let (client_prepared, provider_prepared) = tokio::join!(
            WebSocketConnector::prepare(&url, &client_options, TransportOptions::default()),
            server.accept(),
        );
        let client_prepared = client_prepared.unwrap();
        let provider_prepared = provider_prepared.unwrap();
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

        send_batch(&user, 1).await;

        (server, calc, pt, ct, user)
    });

    // 5. HTTP Stream, SSE, and LongPoll drivers
    let (_hs_s, _hs_t, http_stream_user) = local.block_on(&runtime, connect_http::<ByteStream>());
    let (_he_s, _he_t, http_events_user) = local.block_on(&runtime, connect_http::<EventStream>());
    let (_hp_s, _hp_t, http_poll_user) = local.block_on(&runtime, connect_http::<LongPoll>());

    for count in [1_usize, 128] {
        let mut group = criterion.benchmark_group(format!("drivers/{count} requests"));

        group.bench_function("memory", |bench| {
            let add = duplex_test_support::fixtures::calculator_provider::Add { a: 1, b: 2 };

            bench.iter(|| {
                let futures: Vec<_> = (0..count).map(|_| mem_user.send(&add).unwrap()).collect();

                mem_queue.deliver();
                for future in futures {
                    assert_eq!(black_box(Executor::poll_ready_output(future).unwrap()), 3);
                }
            });
        });
        group.bench_function("worker", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&worker_user, count)));
        });
        group.bench_function("tcp", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&tcp_user, count)));
        });
        group.bench_function("websocket", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&ws_user, count)));
        });
        group.bench_function("http stream", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&http_stream_user, count)));
        });
        group.bench_function("http events", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&http_events_user, count)));
        });
        group.bench_function("http long poll", |bench| {
            bench.iter(|| local.block_on(&runtime, send_batch(&http_poll_user, count)));
        });
    }
}

criterion_group!(drivers, benchmark_drivers);
criterion_main!(drivers);
