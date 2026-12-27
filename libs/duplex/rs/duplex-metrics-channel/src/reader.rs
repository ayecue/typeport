use std::rc::{Rc, Weak};

use duplex_channel::{ChannelOccupancy, ObservedChannel};
use duplex_transport::GaugeSource;

use super::recorder::Recorder;
use super::{ChannelGauges, ChannelMetrics, SampleState};

pub trait ChannelMetricsExt {
    fn metrics(&self) -> Option<ChannelMetricsReader>;
}

impl<T: ObservedChannel + ?Sized> ChannelMetricsExt for T {
    fn metrics(&self) -> Option<ChannelMetricsReader> {
        let source = self.observation()?;

        Some(ChannelMetricsReader {
            recorder: source.recorder.downcast().ok()?,
            owner: source.owner,
        })
    }
}

#[derive(Clone)]
pub struct ChannelMetricsReader {
    recorder: Rc<Recorder>,
    owner: Weak<dyn GaugeSource<ChannelOccupancy>>,
}

impl ChannelMetricsReader {
    pub fn read(&self) -> ChannelMetrics {
        self.sample(false)
    }

    /// Scans the exchange arena for blocked writers. The final sample already includes this scan.
    pub fn read_detailed(&self) -> ChannelMetrics {
        self.sample(true)
    }

    fn sample(&self, detailed: bool) -> ChannelMetrics {
        let mut sample = self.recorder.snapshot.get();

        if sample.state == SampleState::Live {
            if let Some(owner) = self.owner.upgrade() {
                sample.gauges = Some(ChannelGauges::new(
                    owner.gauges(detailed),
                    self.recorder.health.get(),
                ));
            } else {
                sample.state = SampleState::Detached;
            }
        }

        sample
    }
}

#[cfg(test)]
#[path = "tests/reader.rs"]
mod tests;
