use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use duplex_core::{ConnectionId, Role};

use super::EndpointTransport;
use crate::dispatch::FragmentMark;
use crate::keys::EndpointId;
use crate::state::TransportState;
use crate::{Driver, Transport};

/// Endpoint callbacks use a weak reference to avoid a cycle with their transport.
pub struct WeakEndpoint<D: Driver> {
    pub(super) transport: Weak<TransportState<D>>,
    pub(super) channel: u32,
    pub(super) role: Role,
    pub(super) id: Cell<Option<EndpointId>>,
    pub(super) paused: Cell<bool>,
    pub(super) marks: RefCell<Vec<FragmentMark>>,
    pub(super) bindings: RefCell<Vec<ConnectionId>>,
}

impl<D: Driver> WeakEndpoint<D> {
    pub fn upgrade(self: &Rc<Self>) -> Option<EndpointTransport<D>> {
        self.id.get()?;

        Some(EndpointTransport {
            transport: Transport::from_state(self.transport.upgrade()?),
            endpoint: Rc::clone(self),
        })
    }
}
