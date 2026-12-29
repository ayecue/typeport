use std::cell::{Cell, RefCell};
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};

use crate::driver::{Driver, TimerOf};

pub(in crate::output) struct DeliveryClock<D: Driver> {
    revision: Cell<u64>,
    registration: Cell<Option<(Duration, u64)>>,
    timer: RefCell<Option<TimerOf<D>>>,
}

impl<D: Driver> Default for DeliveryClock<D> {
    fn default() -> Self {
        Self {
            revision: Cell::default(),
            registration: Cell::default(),
            timer: RefCell::default(),
        }
    }
}

impl<D: Driver> DeliveryClock<D> {
    pub(in crate::output::delivery) fn cancel(&self) {
        self.begin_update();
        self.registration.take();
        self.timer.take();
    }

    pub(in crate::output::delivery) fn take_due(&self, generation: u64) -> bool {
        if self
            .registration
            .get()
            .is_none_or(|(_, id)| id != generation)
        {
            return false;
        }

        self.cancel();

        true
    }

    pub(in crate::output) fn begin_update(&self) -> u64 {
        self.revision.update(|value| value.wrapping_add(1));

        self.revision.get()
    }

    pub(in crate::output) fn is_current(&self, revision: u64) -> bool {
        revision == self.revision.get()
    }

    pub(in crate::output) fn schedule(
        &self,
        revision: u64,
        driver: &D,
        deadline: Option<Duration>,
        create_timeout: impl FnOnce(u64) -> Box<dyn FnOnce()>,
    ) {
        if !self.is_current(revision) || self.registration.get().map(|(due, _)| due) == deadline {
            return;
        }

        // A zero-delay callback can run before schedule_timeout returns its handle.
        self.registration.set(deadline.map(|time| (time, revision)));
        self.timer.take();

        let Some(time) = deadline else { return };
        let scheduler = driver.scheduler();
        let delay = time.saturating_sub(scheduler.now());

        if self.registration.get() != Some((time, revision)) {
            return;
        }

        let timer = scheduler.schedule_timeout(delay, create_timeout(revision));

        if self.registration.get() == Some((time, revision)) {
            self.timer.replace(Some(timer));
        }
    }
}
