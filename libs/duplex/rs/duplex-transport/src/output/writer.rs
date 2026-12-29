mod capacity;
mod delivery;
mod encoding;
mod flush;
mod submission;

use std::cell::RefCell;
use std::rc::Rc;

use typecast_stream::OutboundPool;

use super::capacity::WriteCapacity;
use super::delivery::DeliverySchedule;
use super::drain::{Drain, DrainRegistry};
use super::flush::FlushSchedule;
use super::ordered::{OrderedPass, OrderedStorage, OrderedStrategyFactory};
use super::submission::RecordSubmission;
use crate::driver::Driver;
use crate::lifecycle::Teardown;

pub(crate) struct TransportWriter<D: Driver> {
    pub(crate) observer: Option<Rc<dyn crate::TransportObserver>>,
    storage: RefCell<OrderedStorage>,
    pass: RefCell<OrderedPass>,
    batches: Rc<OutboundPool>,
    flush: FlushSchedule,
    submission: RecordSubmission,
    capacity: WriteCapacity<D>,
    delivery: DeliverySchedule<D>,
    drains: DrainRegistry,
}

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn new(
        factory: Option<&dyn crate::TransportObserverFactory>,
        ordered_strategy: Option<&dyn OrderedStrategyFactory>,
    ) -> Self {
        let pass = OrderedPass::from_factory(ordered_strategy);
        let initial_threshold = pass.flush_threshold(0);

        Self {
            observer: factory
                .map(|factory| factory.create(D::COMPLETION, D::REPORTS_WRITE_FAILURES)),
            storage: RefCell::new(OrderedStorage::with_reserved_header(
                D::RESERVED_HEADER_BYTES,
            )),
            pass: RefCell::new(pass),
            batches: Rc::default(),
            flush: FlushSchedule::new(initial_threshold),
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
        let bytes = OrderedStorage::byte_counts(&self.storage);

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
        self.pass.borrow_mut().reset();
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
