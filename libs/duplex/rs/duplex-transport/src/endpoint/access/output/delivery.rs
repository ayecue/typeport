use duplex_core::ConnectionId;
use duplex_strategy::{BindingId, Bundle, DeliveryStatus, Strategy};

use crate::endpoint::EndpointTransport;
use crate::{Driver, Error};

impl<D: Driver> EndpointTransport<D> {
    pub fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        self.check_registration()?;

        self.transport.register_strategy(strategy)
    }

    pub fn bind_delivery<S: Strategy>(
        &self,
        connection: ConnectionId,
        message: u32,
        bundle: Bundle,
        options: S::Options,
    ) -> Result<(), Error> {
        self.check_registration()?;

        // Strategy::bind may detach its own registration.
        let is_new = !self.endpoint.bindings.borrow().contains(&connection);

        if is_new {
            self.endpoint.bindings.borrow_mut().push(connection);
        }

        let result =
            self.state()
                .bind_delivery::<S>(self.route(Some(connection)), message, bundle, options);

        if is_new && result.is_err() {
            self.remove_binding(connection);
        }

        result
    }

    pub fn delivery_binding(
        &self,
        connection: ConnectionId,
        message: u32,
    ) -> Result<(BindingId, usize), Error> {
        self.check_registration()?;

        self.state()
            .delivery_binding(self.route(Some(connection)), message)
    }

    pub fn submit(
        &self,
        connection: ConnectionId,
        message: u32,
        binding: BindingId,
        key: u32,
        bytes: Vec<u8>,
    ) -> Result<DeliveryStatus, Error> {
        self.check_registration()?;

        self.state()
            .submit(self.route(Some(connection)), message, binding, key, bytes)
    }

    pub fn invalidate(&self, connection: ConnectionId, message: u32, key: u32) -> bool {
        self.reason().is_none()
            && self
                .state()
                .invalidate(self.route(Some(connection)), message, key)
    }

    pub fn flush_delivery(&self, connection: ConnectionId) {
        if self.reason().is_none() {
            self.state().flush_delivery(self.route(Some(connection)));
        }
    }

    pub fn release(&self, connection: ConnectionId) {
        if self.endpoint.id.get().is_some() {
            self.remove_binding(connection);
            self.state().release(self.route(Some(connection)));
        }
    }

    fn remove_binding(&self, connection: ConnectionId) {
        self.endpoint
            .bindings
            .borrow_mut()
            .retain(|id| *id != connection);
    }
}
