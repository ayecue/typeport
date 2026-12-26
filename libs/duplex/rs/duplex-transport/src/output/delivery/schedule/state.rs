use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

use super::clock::DeliveryClock;
use crate::driver::Driver;
use crate::frame::Route;
use crate::output::delivery::checkout::{CallbackGuard, Checkout};
use crate::output::delivery::registry::DeliveryRegistry;

pub(in crate::output) struct DeliverySchedule<D: Driver> {
    pub(in crate::output::delivery) registry: RefCell<Option<Box<DeliveryRegistry>>>,
    pub(in crate::output::delivery) registered: Cell<bool>,
    pub(in crate::output::delivery) in_callback: Cell<bool>,
    pub(in crate::output::delivery) wrote_during_advance: Cell<bool>,
    pub(in crate::output::delivery) pending_abort: Cell<bool>,
    pub(in crate::output::delivery) pending_releases: RefCell<VecDeque<Route>>,
    pub(in crate::output::delivery) needs_refresh: Cell<bool>,
    pub(in crate::output) clock: DeliveryClock<D>,
}

impl<D: Driver> Default for DeliverySchedule<D> {
    fn default() -> Self {
        Self {
            registry: RefCell::default(),
            registered: Cell::new(false),
            in_callback: Cell::new(false),
            wrote_during_advance: Cell::new(false),
            pending_abort: Cell::new(false),
            pending_releases: RefCell::default(),
            needs_refresh: Cell::new(false),
            clock: DeliveryClock::default(),
        }
    }
}

impl<D: Driver> DeliverySchedule<D> {
    pub(in crate::output) fn record_write(&self) {
        if self.in_callback.get() {
            self.wrote_during_advance.set(true);
        }
    }

    pub(in crate::output) fn is_registered(&self) -> bool {
        self.registered.get()
    }

    pub(in crate::output) fn needs_refresh(&self) -> bool {
        self.needs_refresh.get() && !self.in_callback.get()
    }

    pub(in crate::output) fn abort(&self) {
        self.registered.set(false);
        self.needs_refresh.set(false);
        self.clock.cancel();
        self.pending_releases.borrow_mut().clear();

        if self.in_callback.get() {
            self.pending_abort.set(true);

            return;
        }

        let Some(mut registry) = self.registry.borrow_mut().take() else {
            return;
        };
        let _guard = CallbackGuard::enter(&self.in_callback);

        registry.release_all();
        drop(registry);
        self.pending_abort.set(false);
        self.pending_releases.borrow_mut().clear();
    }

    pub(in crate::output) fn snapshot(&self) -> Option<(bool, Option<Duration>, usize)> {
        let mut checkout = Checkout::begin(self)?;

        loop {
            let ready = checkout.registry().is_ready();
            let deadline = checkout.registry().deadline();
            let bytes = checkout.registry().bytes();

            if checkout.is_aborted() {
                return None;
            }

            if checkout.drain_pending_releases() {
                continue;
            }

            self.needs_refresh.set(false);

            return Some((ready, deadline, bytes));
        }
    }

    pub(in crate::output) fn advance_if_due(&self, generation: u64, now: Duration) -> bool {
        if !self.clock.take_due(generation) {
            return false;
        }

        if let Some(mut checkout) = Checkout::begin(self) {
            checkout.advance_all(now);
        }

        self.registered.get()
    }
}
