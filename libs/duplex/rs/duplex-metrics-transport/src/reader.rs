use std::rc::{Rc, Weak};

use duplex_transport::{Driver, GaugeSource, Transport, TransportGauges};

use super::recorder::Recorder;
use super::{SampleState, TransportMetrics};

pub trait TransportMetricsExt {
    fn metrics(&self) -> Option<MetricsReader>;
}

impl<D: Driver> TransportMetricsExt for Transport<D> {
    fn metrics(&self) -> Option<MetricsReader> {
        let source = self.observation()?;

        Some(MetricsReader {
            recorder: source.recorder.downcast().ok()?,
            owner: source.owner,
        })
    }
}

#[derive(Clone)]
pub struct MetricsReader {
    recorder: Rc<Recorder>,
    owner: Weak<dyn GaugeSource<TransportGauges>>,
}

impl MetricsReader {
    pub fn read(&self) -> TransportMetrics {
        let mut sample = self.recorder.snapshot.get();

        if sample.state == SampleState::Live {
            if let Some(owner) = self.owner.upgrade() {
                sample.gauges = Some(owner.gauges(false));
            } else {
                sample.state = SampleState::Detached;
                sample.driver_bytes_last_observed = None;
            }
        }

        sample
    }
}

#[cfg(test)]
#[path = "tests/reader.rs"]
mod tests;
