use std::any::Any;
use std::cell::Cell;
use std::fmt::Debug;
use std::rc::{Rc, Weak};

use super::TransportEnd;
use crate::CompletionMode;

pub trait TransportObserverFactory: Debug + Send + Sync + 'static {
    fn create(
        &self,
        completion: CompletionMode,
        reports_write_failures: bool,
    ) -> Rc<dyn TransportObserver>;
}

pub trait TransportObserver: Any {
    fn record(&self, fact: TransportFact);
    fn begin_end(&self, end: TransportEnd, gauges: TransportGauges);
    fn finish(&self);
}

impl dyn TransportObserver {
    pub(crate) fn publish(&self, fact: TransportFact) {
        crate::ObservationScope::publish(|| self.record(fact));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportFact {
    Received(usize),
    Submitted(usize),
    Completed,
    WriteFailed,
    InvalidBatch,
    MalformedSlice,
    UnroutedSlice,
    CapacityRequested,
    ReadsPaused,
    DriverBytes(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Busy;

pub trait GaugeSource<G> {
    fn gauges(&self, detailed: bool) -> G;
}

/// Only the installing crate knows the concrete recorder. Readers retain no strong owner.
pub struct Observation<G> {
    pub recorder: Rc<dyn Any>,
    pub owner: Weak<dyn GaugeSource<G>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportGauges {
    pub ordered_bytes: Result<usize, Busy>,
    pub strategy_bytes: Result<usize, Busy>,
    pub reserved_bytes: usize,
    pub submission_pending: bool,
    pub waiting_for_capacity: bool,
    pub reads_paused: bool,
    pub ready_dispatch: Result<usize, Busy>,
    pub attached_channels: Result<usize, Busy>,
}

thread_local! {
    static RECORDING: Cell<bool> = const { Cell::new(false) };
}

/// The integration traits cross crate boundaries. Reject nested publications even if
/// an invalid recorder calls a different producer on the same thread.
pub struct ObservationScope(());

impl ObservationScope {
    pub fn publish(update: impl FnOnce()) {
        if RECORDING.replace(true) {
            // A nested teardown guard must not cause a second panic during unwind.
            assert!(
                std::thread::panicking(),
                "a recorder re-entered the runtime"
            );

            return;
        }

        let _scope = Self(());

        update();
    }
}

impl Drop for ObservationScope {
    fn drop(&mut self) {
        RECORDING.set(false);
    }
}
