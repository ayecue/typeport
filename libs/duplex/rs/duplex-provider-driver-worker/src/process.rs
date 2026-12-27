use duplex_core::ProviderSide;
use duplex_transport::RoleAttachment;
use duplex_transport_stream::StreamFamily;
pub use duplex_transport_worker::process::*;

/// Provider channels on either end of a child process's standard streams.
#[derive(Clone, Copy)]
pub struct ProviderProcess;

impl RoleAttachment for ProviderProcess {
    type Side = ProviderSide;
    type TransportKind = StreamFamily;
}

#[cfg(test)]
#[path = "tests/process.rs"]
mod tests;
