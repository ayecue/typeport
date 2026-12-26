use std::cell::{Cell, RefCell};
use std::time::Duration;

use duplex_scheduler::Scheduler;

use super::grant::WriteGrants;
use crate::driver::{Driver, TimerOf};

const CAPACITY_RETRY: Duration = Duration::from_millis(10);

pub(super) struct CapacityWakeup<D: Driver> {
    requested: Cell<bool>,
    delivery_waiting: Cell<bool>,
    record_waiting: Cell<bool>,
    retry: RefCell<Option<TimerOf<D>>>,
}

impl<D: Driver> Default for CapacityWakeup<D> {
    fn default() -> Self {
        Self {
            requested: Cell::new(false),
            delivery_waiting: Cell::new(false),
            record_waiting: Cell::new(false),
            retry: RefCell::default(),
        }
    }
}

impl<D: Driver> CapacityWakeup<D> {
    pub(super) fn is_requested(&self) -> bool {
        self.requested.get()
    }

    pub(super) fn clear(&self) {
        self.retry.take();
        self.requested.set(false);
        self.delivery_waiting.set(false);
        self.record_waiting.set(false);
    }

    pub(super) fn begin_retry(&self) -> bool {
        self.retry.take();

        self.delivery_waiting.replace(false) || self.record_waiting.get()
    }

    pub(super) fn is_record_waiting(&self) -> bool {
        self.record_waiting.get()
    }

    pub(super) fn wait_for_record(
        &self,
        grants: &WriteGrants,
        driver: &D,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.record_waiting.set(true);
        self.schedule_retry(grants, driver, false, on_retry);
    }

    pub(super) fn resume_record(&self, grants: &WriteGrants) {
        if self.record_waiting.replace(false) {
            self.cancel_unused_retry(grants);
        }
    }

    pub(super) fn request(
        &self,
        grants: &WriteGrants,
        driver: &D,
        in_flight: bool,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.requested.set(true);
        self.schedule_retry(grants, driver, in_flight, on_retry);
    }

    pub(super) fn finish_request(&self, grants: &WriteGrants) {
        self.requested.set(false);
        self.cancel_unused_retry(grants);
    }

    pub(super) fn update_delivery(
        &self,
        waiting: bool,
        grants: &WriteGrants,
        driver: &D,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.delivery_waiting.set(waiting);

        if waiting {
            self.schedule_retry(grants, driver, false, on_retry);
        } else {
            self.cancel_unused_retry(grants);
        }
    }

    pub(super) fn cancel_unused_retry(&self, grants: &WriteGrants) {
        if !self.needs_retry(grants) {
            self.retry.take();
        }
    }

    fn needs_retry(&self, grants: &WriteGrants) -> bool {
        self.record_waiting.get()
            || self.delivery_waiting.get()
            || (self.requested.get() && !grants.is_granted())
    }

    fn schedule_retry(
        &self,
        grants: &WriteGrants,
        driver: &D,
        in_flight: bool,
        on_retry: impl FnOnce() + 'static,
    ) {
        if in_flight || driver.notifies_capacity() {
            self.retry.take();

            return;
        }

        if !self.needs_retry(grants) || self.retry.borrow().is_some() {
            return;
        }

        // Some drivers report queue depth without notifying the transport when it decreases.
        let timer = driver
            .scheduler()
            .schedule_timeout(CAPACITY_RETRY, Box::new(on_retry));

        // Scheduling can reenter the writer and change the request or its grant.
        if self.needs_retry(grants) && self.retry.borrow().is_none() {
            self.retry.replace(Some(timer));
        }
    }
}
