use std::time::Duration;

use duplex_strategy::{BindingId, Bundle, DeliveryStatus, DeliverySubmission, Strategy};

use super::TransportWriter;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::error::Error;
use crate::frame::Route;
use crate::lifecycle::Teardown;
use crate::output::{FlushScheduleTarget, ordered};

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn release_route(&self, route: Route) -> bool {
        self.storage.borrow_mut().release_alias(route);

        self.delivery.release(route)
    }

    pub(crate) fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        self.delivery.register(strategy)
    }

    pub(crate) fn delivery_stats<S: Strategy>(&self) -> Result<Option<S::Stats>, crate::Busy> {
        self.delivery.stats::<S>()
    }

    pub(crate) fn needs_delivery_refresh(&self) -> bool {
        self.delivery.needs_refresh()
    }

    pub(crate) fn bind_delivery<S: Strategy>(
        &self,
        route: Route,
        message: u32,
        bundle: Bundle,
        options: S::Options,
    ) -> Result<(), Error> {
        self.delivery.bind::<S>(route, message, bundle, options)
    }

    pub(crate) fn delivery_binding(
        &self,
        route: Route,
        message: u32,
    ) -> Result<(BindingId, usize), Error> {
        self.delivery.binding(route, message)
    }

    pub(crate) fn submit_delivery(
        &self,
        driver: &D,
        endpoints: &EndpointTable,
        route: Route,
        message: u32,
        submission: DeliverySubmission,
        bytes: Vec<u8>,
    ) -> Result<DeliveryStatus, Error> {
        let measure_output_bytes = || {
            let queued_bytes = self.driver_bytes(driver);

            if self
                .capacity
                .has_delivery_capacity(endpoints, &self.storage, queued_bytes)
            {
                self.storage
                    .borrow()
                    .pending_bytes()
                    .saturating_add(queued_bytes)
            } else {
                usize::MAX
            }
        };

        self.delivery
            .submit(route, message, submission, bytes, measure_output_bytes)
    }

    pub(crate) fn invalidate(&self, route: Route, message: u32, key: u32) -> bool {
        self.delivery.invalidate(route, message, key)
    }

    pub(crate) fn flush_delivery(&self, route: Route) -> bool {
        self.delivery.flush(route)
    }

    pub(crate) fn advance_delivery_if_due(&self, generation: u64, now: Duration) -> bool {
        self.delivery.advance_if_due(generation, now)
    }

    pub(crate) fn refresh_delivery_capacity(&self, defer_capacity: impl FnOnce()) {
        let mut teardown = Teardown::default();

        teardown.run(|| self.drains.wake_all());
        if self.capacity.is_capacity_requested() {
            teardown.run(defer_capacity);
        }

        teardown.finish();
    }

    pub(crate) fn schedule_delivery(
        &self,
        driver: &D,
        events: &impl FlushScheduleTarget,
        can_send: bool,
        allow_flush: bool,
        create_timeout: impl FnOnce(u64) -> Box<dyn FnOnce()>,
    ) {
        let Some((ready, deadline, bytes)) = self.delivery.snapshot() else {
            return;
        };

        let clock = &self.delivery.clock;
        let revision = clock.begin_update();
        let mut teardown = Teardown::default();

        if self.storage.borrow_mut().update_delivery(bytes, ready) {
            teardown.run(|| self.refresh_delivery_capacity(|| events.defer_capacity()));
        }

        teardown.run(|| {
            let can_flush =
                ready && can_send && !self.submission.is_in_flight() && !events.has_ended();
            let blocked = can_flush
                && (self.capacity.is_record_waiting()
                    || !driver.is_writable()
                    || self.driver_bytes(driver) >= ordered::MAX_BUFFERED_BYTES);

            if !clock.is_current(revision) {
                return;
            }

            self.capacity
                .update_delivery_retry(blocked, driver, events.create_capacity_retry());
            if can_flush && !blocked && allow_flush && clock.is_current(revision) {
                events.defer_flush();
            }

            clock.schedule(revision, driver, deadline, create_timeout);
        });
        teardown.finish();
    }
}
