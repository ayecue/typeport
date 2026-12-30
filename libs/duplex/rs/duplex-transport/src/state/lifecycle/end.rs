use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::lifecycle::{EndCompletion, EndMonitor, Teardown};
use crate::monitoring::GaugeSource;
use crate::state::TransportState;
use crate::{FailureCategory, TransportEnd};

impl<D: Driver> TransportState<D> {
    pub(crate) fn reason(&self) -> Option<ErrorCode> {
        self.end_details.get().map(|end| end.reason)
    }

    pub(crate) fn end_details(&self) -> Option<TransportEnd> {
        self.end_details.get()
    }

    pub(crate) fn peer_core(&self) -> Option<u8> {
        self.security.peer_core()
    }

    pub(crate) fn end(&self, reason: ErrorCode) {
        self.finish(reason, None);
    }

    pub(crate) fn finish(&self, reason: ErrorCode, failure: Option<FailureCategory>) {
        if self.end_details.get().is_some() {
            self.finish_pending_end();

            return;
        }

        let mut teardown = Teardown::default();
        let _monitor = self.begin_end(TransportEnd { reason, failure }, &mut teardown);

        self.writer.abort(&mut teardown);
        self.input.clear_aliases();
        self.finish_end(reason, teardown);
    }

    fn begin_end(&self, end: TransportEnd, teardown: &mut Teardown) -> EndMonitor {
        self.end_details.set(Some(end));

        let monitor = EndMonitor {
            observer: self.writer.observer.clone(),
            events: self.event_sink(),
        };

        if let Some(observer) = &monitor.observer {
            teardown.run(|| {
                crate::ObservationScope::publish(|| observer.begin_end(end, self.gauges(false)));
            });
        }

        if let Some(events) = &monitor.events {
            teardown.run(|| crate::ObservationScope::publish(|| events.begin_end(end)));
        }

        monitor
    }

    fn finish_end(&self, reason: ErrorCode, mut teardown: Teardown) {
        self.dispatch.clear(&self.hub);
        teardown.run(|| self.driver.handle_end());
        self.close_endpoints(&mut teardown, |endpoint| endpoint.handle_disconnect(reason));
        teardown.finish();
    }

    pub(crate) fn handle_end_of_stream(&self) {
        if self.reason().is_some() {
            return;
        }

        if !self
            .endpoints()
            .iter()
            .any(|endpoint| endpoint.has_pending_close())
        {
            self.handle_disconnect();

            return;
        }

        let reason = ErrorCode::ConnectionLoss;
        // Schedule deliveries from sibling endpoints when this cycle ends.
        let _depth = self.hub.enter_cycle();
        let _completion = EndCompletion::new(self);
        let mut teardown = Teardown::default();

        let end = TransportEnd {
            reason,
            failure: None,
        };

        self.pending_end
            .set(Some(self.begin_end(end, &mut teardown)));
        self.writer.abort(&mut teardown);
        self.input.clear_aliases();
        // No more input can complete a sibling's fragment or free capacity for its requests.
        self.close_endpoints(&mut teardown, |endpoint| {
            if !endpoint.has_pending_close() {
                endpoint.handle_disconnect(reason);
            }
        });
        teardown.finish();
    }

    pub(crate) fn finish_pending_end(&self) {
        if let Some(_monitor) = self.pending_end.take() {
            self.finish_end(ErrorCode::ConnectionLoss, Teardown::default());
        }
    }

    pub(crate) fn handle_disconnect(&self) {
        self.end(ErrorCode::ConnectionLoss);
    }
}
