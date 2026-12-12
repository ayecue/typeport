mod aliases;
mod dispatch;
mod endpoints;
mod inbound;
mod outbox;
mod relay;
mod security;
mod state;
mod work_queue;

use std::rc::{Rc, Weak};

pub(crate) use inbound::{Endpoint, Inbound};
pub use relay::{Port, PortReceiver, PortSender, Relay};
pub(crate) use state::TransportState;
use typecast_stream::Record;

use crate::definition::ErrorCode;
use crate::driver::Driver;

pub struct Transport<D: Driver>(Rc<TransportState<D>>);

pub struct WeakTransport<D: Driver>(Weak<TransportState<D>>);

impl<D: Driver> Transport<D> {
    pub fn new(driver: impl FnOnce(WeakTransport<D>) -> D) -> Self {
        let state = Rc::new_cyclic(|this| {
            TransportState::new(Weak::clone(this), driver(WeakTransport(Weak::clone(this))))
        });

        state.register();

        Self(state)
    }

    pub fn driver(&self) -> &D {
        &self.0.driver
    }

    #[must_use]
    pub fn downgrade(&self) -> WeakTransport<D> {
        WeakTransport(Rc::downgrade(&self.0))
    }

    #[must_use]
    pub fn has_channel(&self, channel: u32, role: crate::definition::Role) -> bool {
        self.0.has_endpoint(channel, role)
    }

    pub fn close_all(&self, reason: ErrorCode) {
        for endpoint in self.0.endpoints() {
            endpoint.close(reason);
        }

        self.0.flush_all();
    }

    pub(crate) fn state(&self) -> &Rc<TransportState<D>> {
        &self.0
    }
}

impl<D: Driver> Clone for Transport<D> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}

impl<D: Driver> WeakTransport<D> {
    #[must_use]
    pub fn upgrade(&self) -> Option<Transport<D>> {
        self.0.upgrade().map(Transport)
    }

    pub fn receive(&self, batch: impl Into<Record>) {
        if let Some(transport) = self.0.upgrade() {
            transport.receive(batch.into());
        }
    }

    pub fn handle_disconnect(&self) {
        if let Some(transport) = self.0.upgrade() {
            transport.handle_disconnect();
        }
    }
}

impl<D: Driver> Clone for WeakTransport<D> {
    fn clone(&self) -> Self {
        Self(Weak::clone(&self.0))
    }
}
