use std::cell::Cell;
use std::rc::Rc;

use duplex_transport::{
    CompletionMode, TransportEnd, TransportFact, TransportGauges, TransportObserver,
    TransportObserverFactory, TransportOptions,
};

use super::{SampleState, TransportMetrics};

pub trait TransportMetricsOptions {
    #[must_use]
    fn with_metrics(self) -> Self;
}

impl TransportMetricsOptions for TransportOptions {
    fn with_metrics(self) -> Self {
        self.with_observer(Factory)
    }
}

#[derive(Debug)]
struct Factory;

impl TransportObserverFactory for Factory {
    fn create(
        &self,
        completion: CompletionMode,
        reports_write_failures: bool,
    ) -> Rc<dyn TransportObserver> {
        Rc::new(Recorder {
            snapshot: Cell::new(TransportMetrics::new(completion, reports_write_failures)),
        })
    }
}

pub(super) struct Recorder {
    pub(super) snapshot: Cell<TransportMetrics>,
}

impl TransportObserver for Recorder {
    fn record(&self, fact: TransportFact) {
        let mut sample = self.snapshot.get();

        if sample.state == SampleState::End {
            return;
        }

        match fact {
            TransportFact::Received(bytes) => sample.receive(bytes),
            TransportFact::Submitted(bytes) => sample.submit(bytes),
            TransportFact::Completed => sample.complete(),
            TransportFact::WriteFailure => sample.fail(),
            TransportFact::InvalidBatch => sample.reject_batch(),
            TransportFact::MalformedSlice => sample.reject_slice(),
            TransportFact::UnroutedSlice => sample.skip_slice(),
            TransportFact::CapacityRequested => sample.request_capacity(),
            TransportFact::ReadPause => sample.pause(),
            TransportFact::DriverBytes(bytes) => sample.driver_bytes_last_observed = Some(bytes),
        }

        self.snapshot.set(sample);
    }

    fn begin_end(&self, end: TransportEnd, gauges: TransportGauges) {
        self.snapshot.update(|sample| TransportMetrics {
            state: SampleState::EndTransition,
            end_details: Some(end),
            gauges: Some(gauges),
            ..sample
        });
    }

    fn finish(&self) {
        self.snapshot.update(|sample| TransportMetrics {
            state: SampleState::End,
            ..sample
        });
    }
}

#[cfg(test)]
#[path = "tests/recorder.rs"]
mod tests;
