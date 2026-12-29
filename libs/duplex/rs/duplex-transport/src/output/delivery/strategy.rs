use duplex_strategy::{BindingId, Bundle, DeliveryError, Strategy};

use super::DeliverySchedule;
use super::checkout::{CallbackGuard, Checkout};
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Route;

impl From<DeliveryError> for Error {
    fn from(error: DeliveryError) -> Self {
        match error {
            DeliveryError::Unavailable => Self::Unavailable,
            DeliveryError::Overload => Self::Rejection(ErrorCode::Overload),
        }
    }
}

impl<D: Driver> DeliverySchedule<D> {
    pub(in crate::output) fn register<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        if self.in_callback.get() {
            return Err(Error::Unavailable);
        }

        if self
            .registry
            .borrow()
            .as_ref()
            .is_some_and(|registry| registry.strategy::<S>().is_some())
        {
            return Err(Error::Unavailable);
        }

        let validation = {
            let _guard = CallbackGuard::enter(&self.in_callback);

            strategy.validate()
        };

        if self.pending_abort.replace(false) {
            self.abort();

            return Err(Error::Unavailable);
        }

        if let Err(error) = validation {
            self.try_release_routes();

            return Err(error.into());
        }

        self.registry
            .borrow_mut()
            .get_or_insert_with(Box::default)
            .push_strategy(strategy);
        self.registered.set(true);
        self.try_release_routes();

        Ok(())
    }

    pub(in crate::output) fn stats<S: Strategy>(&self) -> Result<Option<S::Stats>, crate::Busy> {
        if self.in_callback.get() {
            return Err(crate::Busy);
        }

        let Some(checkout) = Checkout::begin(self) else {
            return Ok(None);
        };

        Ok(checkout.registry().strategy::<S>().map(Strategy::stats))
    }

    pub(in crate::output) fn bind<S: Strategy>(
        &self,
        route: Route,
        message: u32,
        bundle: Bundle,
        options: S::Options,
    ) -> Result<(), Error> {
        let mut checkout = Checkout::begin(self).ok_or(Error::Unavailable)?;
        let binding = checkout
            .registry_mut()
            .bind_prepare::<S>(route, message, bundle, options)?;

        if checkout.is_route_retired(route) {
            checkout
                .registry_mut()
                .release_binding(binding.owner, binding.id);

            return Err(Error::Unavailable);
        }

        checkout.registry_mut().bind_commit(route, message, binding);

        Ok(())
    }

    pub(in crate::output) fn binding(
        &self,
        route: Route,
        message: u32,
    ) -> Result<(BindingId, usize), Error> {
        if self.in_callback.get() || !self.registered.get() {
            return Err(Error::Unavailable);
        }

        self.registry
            .borrow()
            .as_ref()
            .and_then(|registry| registry.binding(route, message))
            .ok_or(Error::Unavailable)
    }

    fn try_release_routes(&self) {
        if self.pending_releases.borrow().is_empty() {
            return;
        }

        if let Some(mut checkout) = Checkout::begin(self) {
            checkout.drain_pending_releases();
        }
    }
}
