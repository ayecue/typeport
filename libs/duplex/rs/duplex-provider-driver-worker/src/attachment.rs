use duplex_core::ProviderSide;
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
use duplex_local_messaging::Port;
#[cfg(any(
    all(feature = "web", target_arch = "wasm32"),
    all(feature = "port", not(target_arch = "wasm32"))
))]
use duplex_transport::PreparedTransport;
use duplex_transport::RoleAttachment;
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
use duplex_transport_worker::PortDriver;
#[cfg(any(
    all(feature = "web", target_arch = "wasm32"),
    all(feature = "port", not(target_arch = "wasm32"))
))]
use duplex_transport_worker::TransportSetup;
use duplex_transport_worker::WorkerFamily;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
use duplex_transport_worker::{MessageTarget, PostMessageDriver};

/// Permits provider channels on a worker transport. Combine it with the client driver's
/// attachment in [`duplex_transport::ClientProviderPair`] to run both roles on one port.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProviderWorker;

impl RoleAttachment for ProviderWorker {
    type Side = ProviderSide;
    type TransportKind = WorkerFamily;
}

impl ProviderWorker {
    /// Call `start` on a Tokio `LocalSet` after registration.
    #[cfg(all(feature = "port", not(target_arch = "wasm32")))]
    pub fn prepare_port(
        port: Port,
        setup: impl Into<TransportSetup>,
    ) -> PreparedTransport<PortDriver<Self>> {
        setup.into().prepare(PortDriver::new(port, Self))
    }

    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    pub fn prepare_message_port(
        target: MessageTarget,
        setup: impl Into<TransportSetup>,
    ) -> PreparedTransport<PostMessageDriver<Self>> {
        setup.into().prepare(PostMessageDriver::new(target, Self))
    }
}

#[cfg(test)]
#[path = "tests/attachment.rs"]
mod tests;
