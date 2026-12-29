use duplex_client_driver_worker::ClientWorker;
use duplex_event_log::{EventLogOptions, LogLevel};
use duplex_metrics_transport::TransportMetricsOptions;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_test_support::ManualScheduler;
use duplex_transport::{Transport, TransportOptions};
use duplex_transport_worker::{MemoryDriver, MemoryPair};

pub struct Peers {
    pub client: Transport<MemoryDriver<ManualScheduler, ClientWorker>>,
    pub provider: Transport<MemoryDriver<ManualScheduler, ProviderWorker>>,
    pub clock: ManualScheduler,
}

impl Peers {
    pub fn new() -> Self {
        let clock = ManualScheduler::default();
        let options = TransportOptions::new()
            .with_metrics()
            .with_logger(LogLevel::Information, 8)
            .unwrap();
        let (client, provider) = MemoryPair::new(clock.clone(), ClientWorker, ProviderWorker)
            .prepare(options.clone(), options);

        Self {
            client: client.start().unwrap(),
            provider: provider.start().unwrap(),
            clock,
        }
    }

    pub fn deliver(&self) {
        while self.clock.run_task() {}
    }
}
