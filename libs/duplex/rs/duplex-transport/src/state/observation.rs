use std::rc::Rc;

use crate::definition::Role;
use crate::driver::Driver;
use crate::monitoring::{GaugeSource, Observation, TransportFact, TransportGauges};
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn observation(&self) -> Option<Observation<TransportGauges>> {
        Some(Observation {
            recorder: self.writer.observer.clone()?,
            owner: self.this.clone(),
        })
    }

    pub(crate) fn event_sink(&self) -> Option<Rc<dyn crate::EventSink>> {
        self.events.clone()
    }

    pub(crate) fn bind_events(
        &self,
        channel: u32,
        role: Role,
    ) -> Option<Box<dyn crate::RouteEvents>> {
        Some(self.event_sink()?.bind(channel, role))
    }

    pub(crate) fn record(&self, fact: impl FnOnce() -> TransportFact) {
        if let Some(observer) = &self.writer.observer {
            observer.publish(fact());
        }
    }
}

impl<D: Driver> GaugeSource<TransportGauges> for TransportState<D> {
    fn gauges(&self, _detailed: bool) -> TransportGauges {
        self.writer.gauges(
            self.input.is_paused(),
            self.dispatch.ready_count(),
            self.endpoints.count(),
        )
    }
}
