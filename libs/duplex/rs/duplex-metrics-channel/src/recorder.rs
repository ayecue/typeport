use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::{
    ChannelFact, ChannelObserver, ChannelObserverFactory, ChannelOccupancy, ChannelOptions, Health,
};
use duplex_core::{ErrorCode, Role};

use super::{ChannelGauges, ChannelMetrics, SampleState};

pub trait ChannelMetricsOptions {
    #[must_use]
    fn with_metrics(self) -> Self;
}

impl ChannelMetricsOptions for ChannelOptions {
    fn with_metrics(self) -> Self {
        self.with_observer(Factory)
    }
}

#[derive(Debug)]
struct Factory;

impl ChannelObserverFactory for Factory {
    fn create(&self, channel: u32, role: Role) -> Rc<dyn ChannelObserver> {
        Rc::new(Recorder {
            snapshot: Cell::new(ChannelMetrics::new(channel, role)),
            health: Cell::new(Health::Healthy),
        })
    }
}

pub(super) struct Recorder {
    pub(super) snapshot: Cell<ChannelMetrics>,
    pub(super) health: Cell<Health>,
}

impl ChannelObserver for Recorder {
    fn record(&self, fact: ChannelFact) {
        let mut sample = self.snapshot.get();

        if sample.state == SampleState::End {
            return;
        }

        match fact {
            ChannelFact::Activated => sample.activate(),
            ChannelFact::Retired => {
                sample.retire();
                self.health.set(Health::Healthy);
            }
            ChannelFact::HealthPublished(health) => self.health.set(health),
            ChannelFact::OverloadReturned => sample.return_overload(),
            ChannelFact::OverloadClosed => sample.close_overload(),
            ChannelFact::InvalidNotification => sample.reject_notification(),
        }

        self.snapshot.set(sample);
    }

    fn begin_end(&self, reason: ErrorCode, occupancy: ChannelOccupancy) {
        self.snapshot.update(|sample| ChannelMetrics {
            state: SampleState::EndTransition,
            close_reason: Some(reason),
            gauges: Some(ChannelGauges::new(occupancy, self.health.get())),
            ..sample
        });
    }

    fn finish(&self) {
        self.snapshot.update(|sample| ChannelMetrics {
            state: SampleState::End,
            ..sample
        });
    }
}

#[cfg(test)]
#[path = "tests/recorder.rs"]
mod tests;
