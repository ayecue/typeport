use std::rc::Rc;

use super::Teardown;
use crate::driver::Driver;
use crate::state::TransportState;

/// Finalize the monitors only after the last endpoint disconnects.
pub(crate) struct EndMonitor {
    pub(crate) events: Option<Rc<dyn crate::EventSink>>,
    pub(crate) observer: Option<Rc<dyn crate::TransportObserver>>,
}

impl Drop for EndMonitor {
    fn drop(&mut self) {
        let mut teardown = Teardown::default();

        if let Some(events) = &self.events {
            teardown.run(|| crate::ObservationScope::publish(|| events.finish()));
        }

        if let Some(observer) = &self.observer {
            teardown.run(|| crate::ObservationScope::publish(|| observer.finish()));
        }

        teardown.finish();
    }
}

/// Finishes a pending end once the queue is empty, even if a handler panics.
pub(crate) struct EndCompletion<'a, D: Driver>(&'a TransportState<D>);

impl<'a, D: Driver> EndCompletion<'a, D> {
    pub(crate) fn new(transport: &'a TransportState<D>) -> Self {
        Self(transport)
    }
}

impl<D: Driver> Drop for EndCompletion<'_, D> {
    fn drop(&mut self) {
        if self.0.reason().is_some() && !self.0.has_queued_work() {
            self.0.finish_pending_end();
        }
    }
}
