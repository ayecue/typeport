use duplex_metrics_transport::TransportMetricsOptions;
use duplex_provider_driver_stream::{ProviderStream, StreamDriver};
use duplex_transport::{Transport, TransportOptions};
use tokio::io::DuplexStream;

pub(super) struct Connection;

impl Connection {
    pub fn start() -> (Transport<StreamDriver<ProviderStream>>, DuplexStream) {
        Self::start_with(TransportOptions::new().with_metrics())
    }

    pub fn start_with(
        options: TransportOptions,
    ) -> (Transport<StreamDriver<ProviderStream>>, DuplexStream) {
        let (stream, peer) = tokio::io::duplex(128);
        let (reader, writer) = tokio::io::split(stream);
        let owner = ProviderStream::prepare(reader, writer, options);

        (owner.start().unwrap(), peer)
    }
}
