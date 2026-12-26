use std::thread;

use duplex_channel::ChannelOptions;
use duplex_client::{Client, ClientChannel};
use duplex_client_driver_worker::{ClientWorker, PortDriver};
use duplex_core::ErrorCode;
use duplex_provider::{Provider, ProviderChannel};
use duplex_provider_driver_worker::ProviderWorker;
use duplex_relay::Relay;
use duplex_test_support::Recorder;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Transport, TransportOptions};
use tokio::task;
use tokio::time::timeout;

use super::pressure::DEADLINE;

pub const LOG_BYTES: usize = 200 * 1024;

pub struct ClientRelay {
    pub user: ClientChannel<User, PortDriver<ClientWorker>>,
    pub worker: Transport<PortDriver<ClientWorker>>,
    pub task: task::JoinHandle<()>,
}

impl ClientRelay {
    pub fn start(host: &Transport<impl Driver>) -> Self {
        let mut worker = None;
        let relay = Relay::spawn::<User>(host, |port| {
            worker = Some(ClientWorker::prepare_port(port, TransportOptions::new()));
        });
        let worker = worker.unwrap();
        let user = WorkerFixture::connect(worker.transport());

        Self {
            user,
            worker: worker.start().unwrap(),
            task: task::spawn_local(relay),
        }
    }
}

pub struct ProviderThread {
    relay: task::JoinHandle<()>,
    thread: thread::JoinHandle<(ErrorCode, Vec<ErrorCode>)>,
}

impl ProviderThread {
    pub fn spawn(host: &Transport<impl Driver>) -> Self {
        let mut thread = None;
        let relay = Relay::spawn::<Calculator>(host, |port| {
            thread = Some(thread::spawn(move || {
                LocalRuntime::run(async {
                    let worker = ProviderWorker::prepare_port(port, TransportOptions::new());
                    let calculator = WorkerFixture::listen(worker.transport());
                    let (ends, record) = Recorder::create();

                    calculator.subscribe_close(move |event| record(event.reason()));

                    let _worker = worker.start().unwrap();
                    let reason = timeout(DEADLINE, calculator.close_event()).await.unwrap();

                    (reason, ends.take())
                })
            }));
        });

        Self {
            relay: task::spawn_local(relay),
            thread: thread.unwrap(),
        }
    }

    pub async fn join(self) -> (ErrorCode, Vec<ErrorCode>) {
        timeout(DEADLINE, self.relay).await.unwrap().unwrap();

        task::spawn_blocking(move || self.thread.join().unwrap())
            .await
            .unwrap()
    }
}

pub struct WorkerFixture;

impl WorkerFixture {
    pub fn connect<D: Driver>(transport: &Transport<D>) -> ClientChannel<User, D> {
        Client::new(transport, ChannelOptions::without_health_checks())
            .connect()
            .unwrap()
    }

    pub fn listen<D: Driver>(transport: &Transport<D>) -> ProviderChannel<Calculator, D> {
        let mut provider = Provider::new(transport, ChannelOptions::without_health_checks());

        Adder.attach(&mut provider);

        provider.listen().unwrap()
    }
}
