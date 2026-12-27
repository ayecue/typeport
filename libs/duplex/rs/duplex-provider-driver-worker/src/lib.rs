mod attachment;
#[cfg(all(not(target_arch = "wasm32"), any(feature = "host", feature = "child")))]
pub mod process;

pub use attachment::ProviderWorker;
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
pub use duplex_transport_worker::PortDriver;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
pub use duplex_transport_worker::{
    BootstrapError, BootstrapPortTable, ClaimError, EventLoop, HostError, InvalidBootstrap,
    WorkerBootstrap, WorkerHost, WorkerListener, WorkerScope,
};
#[cfg(feature = "local")]
pub use duplex_transport_worker::{MemoryDriver, MemoryPair};
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub use duplex_transport_worker::{MessageTarget, PostMessageDriver};
pub use duplex_transport_worker::{TransportSetup, WorkerFamily};

#[cfg(all(test, feature = "port", not(target_arch = "wasm32")))]
#[path = "tests/lib.rs"]
mod tests;
