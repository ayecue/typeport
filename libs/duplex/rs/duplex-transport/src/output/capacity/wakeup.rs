use std::cell::{Cell, RefCell};
use std::time::Duration;

use duplex_scheduler::Scheduler;

use super::grant::WriteGrantState;
use crate::driver::{Driver, TimerOf};

const CAPACITY_RETRY: Duration = Duration::from_millis(10);

#[derive(Clone, Copy, Default)]
struct WakeupState(u8);

impl WakeupState {
    const CAPACITY_REQUEST: Self = Self(1 << 0);
    const DELIVERY_WAIT: Self = Self(1 << 1);
    const RECORD_WAIT: Self = Self(1 << 2);
    const WAITERS: Self = Self::DELIVERY_WAIT.with(Self::RECORD_WAIT);

    fn intersects(self, mask: Self) -> bool {
        self.0 & mask.0 != 0
    }

    const fn with(self, mask: Self) -> Self {
        Self(self.0 | mask.0)
    }

    fn without(self, mask: Self) -> Self {
        Self(self.0 & !mask.0)
    }
}

pub(super) struct CapacityWakeup<D: Driver> {
    state: Cell<WakeupState>,
    retry: RefCell<Option<TimerOf<D>>>,
}

impl<D: Driver> Default for CapacityWakeup<D> {
    fn default() -> Self {
        Self {
            state: Cell::default(),
            retry: RefCell::default(),
        }
    }
}

impl<D: Driver> CapacityWakeup<D> {
    pub(super) fn is_requested(&self) -> bool {
        self.state.get().intersects(WakeupState::CAPACITY_REQUEST)
    }

    pub(super) fn clear(&self) {
        self.retry.take();
        self.state.take();
    }

    pub(super) fn begin_retry(&self) -> bool {
        self.retry.take();

        // A record stays blocked until resume_record runs, even if delivery also needs a retry.
        let before = self.state.get();

        self.state.set(before.without(WakeupState::DELIVERY_WAIT));

        before.intersects(WakeupState::WAITERS)
    }

    pub(super) fn is_record_waiting(&self) -> bool {
        self.state.get().intersects(WakeupState::RECORD_WAIT)
    }

    pub(super) fn await_record(
        &self,
        grants: &WriteGrantState,
        driver: &D,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.state
            .update(|state| state.with(WakeupState::RECORD_WAIT));
        self.schedule_retry(grants, driver, false, on_retry);
    }

    pub(super) fn resume_record(&self, grants: &WriteGrantState) {
        if self.is_record_waiting() {
            self.state
                .update(|state| state.without(WakeupState::RECORD_WAIT));
            self.cancel_unused_retry(grants);
        }
    }

    pub(super) fn request(
        &self,
        grants: &WriteGrantState,
        driver: &D,
        in_flight: bool,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.state
            .update(|state| state.with(WakeupState::CAPACITY_REQUEST));
        self.schedule_retry(grants, driver, in_flight, on_retry);
    }

    pub(super) fn finish_request(&self, grants: &WriteGrantState) {
        self.state
            .update(|state| state.without(WakeupState::CAPACITY_REQUEST));
        self.cancel_unused_retry(grants);
    }

    pub(super) fn update_delivery(
        &self,
        waiting: bool,
        grants: &WriteGrantState,
        driver: &D,
        on_retry: impl FnOnce() + 'static,
    ) {
        if waiting {
            self.state
                .update(|state| state.with(WakeupState::DELIVERY_WAIT));
            self.schedule_retry(grants, driver, false, on_retry);
        } else {
            self.state
                .update(|state| state.without(WakeupState::DELIVERY_WAIT));
            self.cancel_unused_retry(grants);
        }
    }

    pub(super) fn cancel_unused_retry(&self, grants: &WriteGrantState) {
        if !self.needs_retry(grants) {
            self.retry.take();
        }
    }

    fn needs_retry(&self, grants: &WriteGrantState) -> bool {
        let state = self.state.get();

        state.intersects(WakeupState::WAITERS)
            || (state.intersects(WakeupState::CAPACITY_REQUEST) && !grants.is_granted())
    }

    fn schedule_retry(
        &self,
        grants: &WriteGrantState,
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
