use duplex_core::ClientSide;
use duplex_transport::RoleAttachment;
use duplex_transport_stream::StreamFamily;
pub use duplex_transport_worker::process::*;

/// Client channels on either end of a child process's standard streams.
#[derive(Clone, Copy)]
pub struct ClientProcess;

impl RoleAttachment for ClientProcess {
    type Family = StreamFamily;
    type Side = ClientSide;
}
