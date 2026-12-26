mod capacity;
mod delivery;
mod encoding;
mod flush;
mod submission;

use std::cell::RefCell;
use std::rc::Rc;

use typecast_stream::OutboundPool;

use super::batch::{BatchPass, BatchStorage};
use super::capacity::WriteCapacity;
use super::delivery::DeliverySchedule;
use super::drain::{Drain, DrainRegistry};
use super::flush::FlushSchedule;
use super::submission::RecordSubmission;
use crate::driver::Driver;
use crate::lifecycle::Teardown;

pub(crate) struct TransportWriter<D: Driver> {
    pub(crate) observer: Option<Rc<dyn crate::TransportObserver>>,
    storage: RefCell<BatchStorage>,
    pass: RefCell<BatchPass>,
    batches: Rc<OutboundPool>,
    flush: FlushSchedule,
    submission: RecordSubmission,
    capacity: WriteCapacity<D>,
    delivery: DeliverySchedule<D>,
    drains: DrainRegistry,
}

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn new(factory: Option<&dyn crate::TransportObserverFactory>) -> Self {
        Self {
            observer: factory
                .map(|factory| factory.create(D::COMPLETION, D::REPORTS_WRITE_FAILURES)),
            storage: RefCell::new(BatchStorage::with_reserved_header(D::RESERVED_HEADER_BYTES)),
            pass: RefCell::default(),
            batches: Rc::default(),
            flush: FlushSchedule::default(),
            submission: RecordSubmission::default(),
            capacity: WriteCapacity::default(),
            delivery: DeliverySchedule::default(),
            drains: DrainRegistry::default(),
        }
    }

    pub(crate) fn driver_bytes(&self, driver: &D) -> usize {
        let bytes = driver.queued_bytes();

        if let Some(observer) = &self.observer {
            observer.publish(crate::TransportFact::DriverBytes(bytes));
        }

        bytes
    }

    pub(crate) fn gauges(
        &self,
        reads_paused: bool,
        ready_dispatch: Result<usize, crate::Busy>,
        attached_channels: Result<usize, crate::Busy>,
    ) -> crate::TransportGauges {
        let bytes = BatchStorage::byte_counts(&self.storage);

        crate::TransportGauges {
            ordered_bytes: bytes.map(|(ordered, _)| ordered),
            strategy_bytes: bytes.map(|(_, strategy)| strategy),
            reserved_bytes: self.capacity.reservation().map_or(0, |(_, bytes)| bytes),
            submission_pending: self.submission.is_in_flight(),
            waiting_for_capacity: self.capacity.is_capacity_requested(),
            reads_paused,
            ready_dispatch,
            attached_channels,
        }
    }

    pub(crate) fn abort(&self, teardown: &mut Teardown) {
        teardown.run(|| self.delivery.abort());
        self.capacity.abort();
        self.submission.clear();
        self.storage.borrow_mut().clear();
        teardown.run(|| self.drains.wake_all());
    }

    pub(crate) fn drain(&self) -> Drain<'_> {
        self.drains.drain()
    }

    pub(crate) fn wake_drains(&self) {
        self.drains.wake_all();
    }

    pub(crate) fn is_idle(&self) -> bool {
        !self.storage.borrow().has_ready_output()
            && !self.submission.is_in_flight()
            && !self.submission.has_receipts()
    }

    pub(crate) fn has_ready_output(&self) -> bool {
        self.storage.borrow().has_ready_output()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.storage.borrow().is_empty()
    }
}
