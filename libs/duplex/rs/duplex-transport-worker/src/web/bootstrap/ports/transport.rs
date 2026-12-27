use duplex_transport::{DriverCapabilities, StartError};

use crate::WorkerFamily;
use crate::web::message_port::TransportOwner;

/// Erases the attachment type once the application has registered its channels.
pub(in crate::web::bootstrap) trait StartableTransport {
    fn start(&mut self) -> Result<(), StartError>;
}

impl<R: DriverCapabilities<TransportKind = WorkerFamily>> StartableTransport for TransportOwner<R> {
    fn start(&mut self) -> Result<(), StartError> {
        TransportOwner::start(self)
    }
}
