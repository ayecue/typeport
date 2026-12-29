use duplex_strategy::{DeliveryStatus, DeliverySubmission};

use super::DeliverySchedule;
use super::checkout::Checkout;
use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Route;

impl<D: Driver> DeliverySchedule<D> {
    pub(in crate::output) fn submit(
        &self,
        route: Route,
        message: u32,
        submission: DeliverySubmission,
        bytes: Vec<u8>,
        measure_output_bytes: impl Fn() -> usize,
    ) -> Result<DeliveryStatus, Error> {
        let mut checkout = Checkout::begin(self).ok_or(Error::Unavailable)?;

        checkout.advance_all(submission.now);
        checkout.drain_pending_releases();
        if checkout.is_aborted() {
            return Err(Error::Unavailable);
        }

        let (binding, id, previous) = checkout.registry_mut().prepare_submission(
            route,
            message,
            submission,
            &measure_output_bytes,
        )?;

        if checkout.is_route_retired(route) {
            return Err(Error::Unavailable);
        }

        let status = checkout.registry_mut().commit_submission(
            binding,
            route,
            submission.key,
            id,
            previous,
            bytes,
        );

        Ok(status)
    }

    pub(in crate::output) fn invalidate(&self, route: Route, message: u32, key: u32) -> bool {
        let Some(mut checkout) = Checkout::begin(self) else {
            return false;
        };
        let did_remove = checkout.registry_mut().invalidate(route, message, key);

        drop(checkout);

        did_remove && self.registered.get()
    }

    pub(in crate::output) fn flush(&self, route: Route) -> bool {
        let Some(mut checkout) = Checkout::begin(self) else {
            return false;
        };

        checkout.registry_mut().flush(route, || {
            self.pending_abort.get() || self.pending_releases.borrow().contains(&route)
        });
        drop(checkout);

        self.registered.get()
    }

    pub(in crate::output) fn release(&self, route: Route) -> bool {
        if !self.registered.get() {
            return false;
        }

        if self.in_callback.get() {
            let mut routes = self.pending_releases.borrow_mut();

            if !routes.contains(&route) {
                routes.push_back(route);
                self.needs_refresh.set(true);
            }

            return false;
        }

        let Some(mut checkout) = Checkout::begin(self) else {
            return false;
        };

        checkout.registry_mut().release(route);
        drop(checkout);

        self.registered.get()
    }
}
