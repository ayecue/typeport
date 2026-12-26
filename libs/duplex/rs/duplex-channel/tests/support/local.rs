use duplex_client_driver_worker::ClientWorker;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_scheduler::Scheduler;
use duplex_transport::{Transport, TransportOptions};
use duplex_transport_worker::{MemoryDriver, MemoryPair};

type TestPair<S> = (
    Transport<MemoryDriver<S, ClientWorker>>,
    Transport<MemoryDriver<S, ProviderWorker>>,
);

pub struct Local;

impl Local {
    pub fn create_pair<S: Scheduler>(clock: S) -> TestPair<S> {
        Self::create_pair_with_options(
            clock,
            TransportOptions::default(),
            TransportOptions::default(),
        )
    }

    pub fn create_pair_with_options<S: Scheduler>(
        clock: S,
        client: TransportOptions,
        provider: TransportOptions,
    ) -> TestPair<S> {
        let (near, far) =
            MemoryPair::new(clock, ClientWorker, ProviderWorker).prepare(client, provider);

        (near.start().unwrap(), far.start().unwrap())
    }
}
