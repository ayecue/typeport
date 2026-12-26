use std::cell::{Cell, RefCell};
use std::rc::Rc;

use duplex_core::{Capabilities, Role};

use super::{EndpointTransport, WeakEndpoint};
use crate::endpoint::{Endpoint, RegistrationError};
use crate::{Driver, Transport};

impl<D: Driver> Transport<D> {
    pub fn attach_endpoint<E: Endpoint + 'static>(
        &self,
        channel: u32,
        role: Role,
        create: impl FnOnce(Rc<WeakEndpoint<D>>) -> Rc<E>,
    ) -> Result<(EndpointTransport<D>, Rc<E>), RegistrationError> {
        self.check_registration(channel, role)?;

        let endpoint = Rc::new(WeakEndpoint {
            transport: self.state().downgrade(),
            channel,
            role,
            id: Cell::new(None),
            paused: Cell::new(false),
            marks: RefCell::default(),
            bindings: RefCell::default(),
        });
        // The factory can reenter. Don't expose a live handle or borrow the
        // route table until construction has finished successfully.
        let handler = create(Rc::clone(&endpoint));

        self.check_registration(channel, role)?;

        let handler = self.state().attach(channel, role, |id| {
            endpoint.id.set(Some(id));

            handler
        });
        let access = EndpointTransport {
            transport: self.clone(),
            endpoint,
        };

        Ok((access, handler))
    }

    fn check_registration(&self, channel: u32, role: Role) -> Result<(), RegistrationError> {
        if let Some(reason) = self.end_reason() {
            return Err(RegistrationError::TransportEnd(reason));
        }

        if !D::CAPABILITIES.supports(role, Capabilities::NONE) {
            return Err(RegistrationError::UnsupportedRole);
        }

        if self.has_channel(channel, role) {
            return Err(RegistrationError::Duplicate);
        }

        Ok(())
    }
}
