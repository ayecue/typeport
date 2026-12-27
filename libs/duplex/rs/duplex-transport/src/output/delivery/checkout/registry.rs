use std::time::Duration;

use super::CallbackGuard;
use crate::driver::Driver;
use crate::frame::Route;
use crate::output::delivery::DeliverySchedule;
use crate::output::delivery::registry::DeliveryRegistry;

pub(in crate::output::delivery) struct Checkout<'a, D: Driver> {
    schedule: &'a DeliverySchedule<D>,
    registry: Option<Box<DeliveryRegistry>>,
    _guard: CallbackGuard<'a>,
}

impl<'a, D: Driver> Checkout<'a, D> {
    pub(in crate::output::delivery) fn begin(schedule: &'a DeliverySchedule<D>) -> Option<Self> {
        if schedule.in_callback.get() || !schedule.registered.get() {
            return None;
        }

        let registry = schedule.registry.borrow_mut().take()?;

        Some(Self {
            schedule,
            registry: Some(registry),
            _guard: CallbackGuard::enter(&schedule.in_callback),
        })
    }

    pub(in crate::output::delivery) fn registry(&self) -> &DeliveryRegistry {
        self.registry
            .as_deref()
            .expect("checkout holds delivery registry until drop")
    }

    pub(in crate::output::delivery) fn registry_mut(&mut self) -> &mut DeliveryRegistry {
        self.registry
            .as_deref_mut()
            .expect("checkout holds delivery registry until drop")
    }

    pub(in crate::output::delivery) fn is_aborted(&self) -> bool {
        self.schedule.pending_abort.get()
    }

    pub(in crate::output::delivery) fn has_pending_release(&self, route: Route) -> bool {
        self.schedule.pending_releases.borrow().contains(&route)
    }

    pub(in crate::output::delivery) fn is_route_retired(&self, route: Route) -> bool {
        self.is_aborted() || self.has_pending_release(route)
    }

    pub(in crate::output::delivery) fn drain_pending_releases(&mut self) -> bool {
        let mut drained = false;

        while !self.schedule.pending_abort.get() {
            let next = self.schedule.pending_releases.borrow_mut().pop_front();
            let Some(route) = next else {
                break;
            };

            drained = true;
            self.registry_mut().release(route);
        }

        drained
    }

    pub(in crate::output::delivery) fn advance_all(&mut self, now: Duration) {
        let count = self.registry().strategy_count();

        for owner in 0..count {
            if self.is_aborted() {
                return;
            }

            self.drain_pending_releases();
            if self.is_aborted() {
                return;
            }

            let write_flag = &self.schedule.wrote_during_advance;

            self.registry_mut().advance_owner(owner, now, write_flag);
        }
    }
}

impl<D: Driver> Drop for Checkout<'_, D> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.drain_pending_releases();
        }

        if self.is_aborted() {
            self.schedule.pending_releases.borrow_mut().clear();
            self.registry_mut().release_all();
            drop(self.registry.take());
            self.schedule.pending_abort.set(false);
        } else {
            *self.schedule.registry.borrow_mut() = self.registry.take();
        }
    }
}
