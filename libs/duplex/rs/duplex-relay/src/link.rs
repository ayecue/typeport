use std::rc::Rc;

use duplex_core::Role;
use duplex_transport::Driver;
use duplex_transport::endpoint::{EndpointTransport, WeakEndpoint};

use super::forwarder::{RelayClose, RelayForwarder};

pub(crate) struct RelayLink<D: Driver> {
    transport: Rc<WeakEndpoint<D>>,
    forwarder: RelayForwarder,
    close: RelayClose,
}

impl<D: Driver> RelayLink<D> {
    pub(crate) fn new(transport: Rc<WeakEndpoint<D>>, channel: u32, role: Role) -> Rc<Self> {
        Rc::new(Self {
            transport,
            forwarder: RelayForwarder::new(channel, role),
            close: RelayClose::default(),
        })
    }

    pub(crate) fn transport(&self) -> Option<EndpointTransport<D>> {
        self.transport.upgrade()
    }

    pub(crate) fn forwarder(&self) -> &RelayForwarder {
        &self.forwarder
    }

    pub(crate) fn close(&self) -> &RelayClose {
        &self.close
    }

    pub(crate) fn pause_reads(&self) {
        if let Some(transport) = self.transport.upgrade() {
            transport.pause_reads();
        }
    }

    pub(crate) fn resume_reads(&self) {
        if let Some(transport) = self.transport.upgrade() {
            transport.resume_reads();
        }
    }
}
