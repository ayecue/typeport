mod family;
#[cfg(feature = "local")]
mod local;
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
mod port;
mod setup;
#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod web;

pub use family::WorkerFamily;
#[cfg(feature = "local")]
pub use local::{MemoryDriver, MemoryPair};
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
pub use port::PortDriver;
pub use setup::TransportSetup;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
pub use web::{
    BootstrapError, BootstrapPortTable, ClaimError, EventLoop, HostError, InvalidBootstrap,
    WorkerBootstrap, WorkerHost, WorkerListener, WorkerScope,
};
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub use web::{MessageTarget, PostMessageDriver};

#[cfg(all(not(target_arch = "wasm32"), any(feature = "host", feature = "child")))]
pub mod process;
