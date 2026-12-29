use duplex_channel::ChannelOptions;
use duplex_client_driver_worker::ClientWorker;
use duplex_core::Role;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_relay::Relay;
use duplex_scheduler::Scheduler;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::{ManualScheduler, Memory, MemoryQueue};
use duplex_transport::frame::CORE_MAJOR;
use duplex_transport::{Driver, PreparedTransport, Transport, TransportOptions};
use duplex_transport_worker::{MemoryDriver, MemoryPair};

pub type ClientEnd<S> = MemoryDriver<S, ClientWorker>;
pub type ProviderEnd<S> = MemoryDriver<S, ProviderWorker>;

#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
pub const RELAY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

pub struct LocalPair;

impl LocalPair {
    pub const CHANNEL: u32 = 1;
    pub const PING: &[u8] = &[CORE_MAJOR, 1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0x88];

    pub fn create_scheduler() -> (ManualScheduler, MemoryQueue) {
        let (host, _remote, queue) = Memory::create_transports();

        (host.driver().scheduler().clone(), queue)
    }

    pub fn prepare<S: Scheduler>(
        scheduler: S,
    ) -> (
        PreparedTransport<ClientEnd<S>>,
        PreparedTransport<ProviderEnd<S>>,
    ) {
        MemoryPair::new(scheduler, ClientWorker, ProviderWorker)
            .prepare(TransportOptions::default(), TransportOptions::default())
    }

    pub fn start<S: Scheduler>(
        scheduler: S,
    ) -> (Transport<ClientEnd<S>>, Transport<ProviderEnd<S>>) {
        let (client, provider) = Self::prepare(scheduler);

        (
            client.start().expect("the client end starts"),
            provider.start().expect("the provider end starts"),
        )
    }

    pub fn connect<D: Driver>(transport: &Transport<D>) -> duplex_client::ClientChannel<User, D> {
        duplex_client::Client::<User, _>::new(transport, ChannelOptions::default())
            .connect()
            .expect("the client attaches")
    }

    pub fn listen<D: Driver>(
        transport: &Transport<D>,
    ) -> duplex_provider::ProviderChannel<Calculator, D> {
        let mut calculator =
            duplex_provider::Provider::<Calculator, _>::new(transport, ChannelOptions::default());

        Adder.attach(&mut calculator);

        calculator.listen().expect("the provider attaches")
    }

    pub fn spawn_relay<D: Driver>(
        transport: &Transport<D>,
        role: Role,
    ) -> (Relay<D>, duplex_local_messaging::Port) {
        let mut port = None;
        let relay = Relay::spawn_channel(transport, Self::CHANNEL, role, |created| {
            port = Some(created);
        });

        (relay, port.expect("the relay provides a port"))
    }
}
