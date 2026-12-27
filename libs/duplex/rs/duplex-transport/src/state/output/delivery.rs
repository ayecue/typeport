use duplex_scheduler::Clock;
use duplex_strategy::{BindingId, Bundle, DeliveryStatus, Strategy};

use crate::driver::Driver;
use crate::error::Error;
use crate::frame::Route;
use crate::lifecycle::Teardown;
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn release(&self, route: Route) {
        if self.writer.release_route(route) {
            self.schedule_delivery(true);
            self.writer
                .refresh_delivery_capacity(|| self.defer_capacity());
        }
    }

    pub(crate) fn register_strategy<S: Strategy>(&self, strategy: S) -> Result<(), Error> {
        let result = self.writer.register_strategy(strategy);

        self.refresh_after_callback();

        result
    }

    pub(crate) fn delivery_stats<S: Strategy>(&self) -> Result<Option<S::Stats>, crate::Busy> {
        let stats = self.writer.delivery_stats::<S>();

        self.refresh_after_callback();

        stats
    }

    // Even a read-only callback can close another channel. Its route can only be
    // released once the callback returns the registry to the writer.
    fn refresh_after_callback(&self) {
        if self.writer.needs_delivery_refresh() {
            self.schedule_delivery(true);
        }
    }

    pub(crate) fn bind_delivery<S: Strategy>(
        &self,
        route: Route,
        message: u32,
        bundle: Bundle,
        options: S::Options,
    ) -> Result<(), Error> {
        let result = self
            .writer
            .bind_delivery::<S>(route, message, bundle, options);

        self.refresh_after_callback();

        result
    }

    pub(crate) fn delivery_binding(
        &self,
        route: Route,
        message: u32,
    ) -> Result<(BindingId, usize), Error> {
        self.writer.delivery_binding(route, message)
    }

    pub(crate) fn submit(
        &self,
        route: Route,
        message: u32,
        binding: BindingId,
        key: u32,
        bytes: Vec<u8>,
    ) -> Result<DeliveryStatus, Error> {
        self.check_output()?;

        let result = self.writer.submit_delivery(
            &self.driver,
            &self.endpoints,
            route,
            message,
            duplex_strategy::DeliverySubmission {
                binding,
                key,
                bytes: bytes.len(),
                now: self.driver.scheduler().now(),
            },
            bytes,
        );

        self.schedule_delivery(true);

        result
    }

    pub(crate) fn invalidate(&self, route: Route, message: u32, key: u32) -> bool {
        let did_remove = self.writer.invalidate(route, message, key);

        if did_remove || self.writer.needs_delivery_refresh() {
            self.schedule_delivery(true);
        }

        did_remove
    }

    pub(crate) fn flush_delivery(&self, route: Route) {
        if self.writer.flush_delivery(route) {
            self.schedule_delivery(true);
        }
    }

    pub(super) fn schedule_delivery(&self, allow_flush: bool) {
        let can_send = self.permits_output();
        let transport = self.downgrade();

        self.writer
            .schedule_delivery(&self.driver, self, can_send, allow_flush, |generation| {
                Box::new(move || {
                    if let Some(state) = transport.upgrade() {
                        let now = state.driver.scheduler().now();

                        // The timer is consumed before advance calls user code. Preserve sibling
                        // deadlines even if a callback panics, then propagate the original panic.
                        let mut callbacks = Teardown::default();
                        let mut reschedule = true;

                        callbacks.run(|| {
                            reschedule = state.writer.advance_delivery_if_due(generation, now);
                        });
                        if reschedule {
                            callbacks.run(|| state.schedule_delivery(true));
                        }

                        callbacks.finish();
                    }
                })
            });
    }
}
