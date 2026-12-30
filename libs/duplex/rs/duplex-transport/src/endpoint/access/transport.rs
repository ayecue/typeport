use std::rc::Rc;

use duplex_core::{ConnectionId, ErrorCode};

use super::WeakEndpoint;
use crate::endpoint::Endpoint;
use crate::frame::Route;
use crate::lifecycle::Teardown;
use crate::state::TransportState;
use crate::{Driver, Error, Transport};

/// Access to one registration. Detaching invalidates every copy, even if the
/// next endpoint uses the same channel, role and connection ID.
pub struct EndpointTransport<D: Driver> {
    pub(super) transport: Transport<D>,
    pub(super) endpoint: Rc<WeakEndpoint<D>>,
}

impl<D: Driver> EndpointTransport<D> {
    pub(super) fn state(&self) -> &TransportState<D> {
        self.transport.state()
    }

    pub(super) fn route(&self, connection: Option<ConnectionId>) -> Route {
        Route {
            from: self.endpoint.role,
            channel: self.endpoint.channel,
            connection,
        }
    }

    pub(super) fn check_registration(&self) -> Result<(), Error> {
        if let Some(reason) = self.reason() {
            return Err(Error::ChannelEnd(reason));
        }

        Ok(())
    }

    pub async fn drain(&self) -> Result<(), Error> {
        self.transport.drain().await
    }

    pub fn queued_bytes(&self) -> usize {
        self.transport.driver().queued_bytes()
    }

    pub fn scheduler(&self) -> &D::Scheduler {
        self.transport.driver().scheduler()
    }

    pub fn random_bytes(&self) -> [u8; 16] {
        self.transport.driver().random_bytes()
    }

    pub fn reason(&self) -> Option<ErrorCode> {
        self.transport.end_reason().or_else(|| {
            self.endpoint
                .id
                .get()
                .is_none()
                .then_some(ErrorCode::ClosedChannel)
        })
    }

    /// Core major in the unauthenticated batch header of the failed secure handshake, if it differs from the local one.
    pub fn peer_core(&self) -> Option<u8> {
        self.state().peer_core()
    }

    pub fn is_active(&self) -> bool {
        self.endpoint.id.get().is_some() && self.state().is_active()
    }

    pub fn endpoint(&self) -> Option<Rc<dyn Endpoint>> {
        self.state().resolve_endpoint(self.endpoint.id.get()?)
    }

    pub fn detach(&self) {
        let Some(id) = self.endpoint.id.take() else {
            return;
        };
        let mut teardown = Teardown::default();

        // Retire bindings while this registration still excludes its successor.
        for connection in self.endpoint.bindings.take() {
            teardown.run(|| self.state().release(self.route(Some(connection))));
        }

        teardown.run(|| self.state().detach(id));
        for mark in self.endpoint.marks.take() {
            teardown.run(|| self.state().release_fragment_mark(mark));
        }

        if self.endpoint.paused.take() {
            teardown.run(|| self.state().resume_reads());
        }

        teardown.finish();
    }
}
