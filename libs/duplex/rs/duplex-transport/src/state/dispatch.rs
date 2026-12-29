use std::rc::{Rc, Weak};
use std::time::Duration;

use duplex_scheduler::{Clock, Scheduler};

use crate::dispatch::{DispatchSource, FragmentMark};
use crate::driver::Driver;
use crate::hub::{ProcessResult, ScheduleTarget};
use crate::keys::{EndpointId, TransportId, WorkToken};
use crate::lifecycle::EndCompletion;
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn register(self: &Rc<Self>) {
        let this: Weak<dyn ScheduleTarget> = Rc::downgrade(self) as Weak<dyn ScheduleTarget>;

        self.slot.set(Some(self.hub.register(this)));
    }

    fn slot(&self) -> TransportId {
        self.slot
            .get()
            .expect("a transport registers with its hub when made")
    }

    pub(crate) fn has_queued_work(&self) -> bool {
        self.dispatch.has_queued_work()
    }

    pub(crate) fn reserve_fragment_mark(&self) -> FragmentMark {
        self.dispatch.reserve_fragment_mark()
    }

    pub(crate) fn enqueue_at_mark(
        &self,
        mark: FragmentMark,
        endpoint: EndpointId,
        work: WorkToken,
    ) {
        self.dispatch
            .enqueue_at_mark(mark, endpoint, work, &self.hub, self.slot(), || {
                self.pause_reads();
            });
    }

    pub(crate) fn release_fragment_mark(&self, mark: FragmentMark) {
        self.dispatch
            .release_fragment_mark(mark, &self.hub, self.slot(), || self.pause_reads());
    }

    pub(crate) fn enqueue(&self, endpoint: EndpointId, work: WorkToken) {
        self.dispatch
            .enqueue(endpoint, work, &self.hub, self.slot(), || {
                self.pause_reads();
            });
    }

    pub(crate) fn resume_dispatch(&self) {
        self.dispatch.resume(&self.hub, self.slot());
    }
}

impl<D: Driver> ScheduleTarget for TransportState<D> {
    fn process_next(&self, limit: usize, budget: Duration) -> ProcessResult {
        let _completion = EndCompletion::new(self);

        self.dispatch
            .process_next(self, &self.endpoints, &self.hub, self.slot(), limit, budget)
    }

    fn defer(&self, task: Box<dyn FnOnce()>) {
        self.driver.scheduler().defer(task);
    }
}

impl<D: Driver> Drop for TransportState<D> {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.get() {
            self.dispatch.clear(&self.hub);
            self.hub.unregister(slot);
        }
    }
}

impl<D: Driver> DispatchSource for TransportState<D> {
    fn clock(&self) -> &impl Clock {
        self.driver.scheduler()
    }

    fn has_capacity(&self) -> bool {
        self.has_capacity()
    }

    fn request_capacity(&self) {
        self.request_capacity();
    }

    fn resume_reads(&self) {
        self.resume_reads();
    }
}
