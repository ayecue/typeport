use std::cell::RefCell;

use super::FramePermit;
use super::grant::WriteGrantState;
use super::occupancy::Occupancy;
use super::wakeup::CapacityWakeup;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::keys::{EndpointId, WriteWaiterKey};
use crate::output::ordered::OrderedStorage;

pub(in crate::output) struct WriteCapacity<D: Driver> {
    pub(super) occupancy: Occupancy,
    pub(super) grants: WriteGrantState,
    pub(super) wakeup: CapacityWakeup<D>,
}

impl<D: Driver> Default for WriteCapacity<D> {
    fn default() -> Self {
        Self {
            occupancy: Occupancy::default(),
            grants: WriteGrantState::default(),
            wakeup: CapacityWakeup::default(),
        }
    }
}

impl<D: Driver> WriteCapacity<D> {
    pub(in crate::output) fn abort(&self) {
        self.occupancy.clear_reservation();
        self.grants.clear();
        self.wakeup.clear();
    }

    pub(in crate::output) fn is_blocked_for_write(&self) -> bool {
        self.occupancy.is_occupied() | self.grants.is_granted()
    }

    pub(crate) fn reserve_frame(&self) -> FramePermit<'_> {
        self.occupancy.reserve_frame()
    }

    pub(in crate::output) fn consume_turn(&self) {
        self.grants.consume_turn();
    }

    pub(in crate::output) fn is_capacity_requested(&self) -> bool {
        self.wakeup.is_requested()
    }

    pub(in crate::output) fn reservation(&self) -> Option<(EndpointId, usize)> {
        self.occupancy.reservation()
    }

    pub(in crate::output) fn begin_retry(&self) -> bool {
        self.wakeup.begin_retry()
    }

    pub(in crate::output) fn is_record_waiting(&self) -> bool {
        self.wakeup.is_record_waiting()
    }

    pub(in crate::output) fn await_record(&self, driver: &D, on_retry: impl FnOnce() + 'static) {
        self.wakeup.await_record(&self.grants, driver, on_retry);
    }

    pub(in crate::output) fn resume_record(&self) {
        self.wakeup.resume_record(&self.grants);
    }

    pub(in crate::output) fn grant_write(&self, endpoint: EndpointId, key: WriteWaiterKey) {
        self.grants.grant(endpoint, key);
        self.wakeup.cancel_unused_retry(&self.grants);
    }

    pub(in crate::output) fn release_write_grant(
        &self,
        endpoint: EndpointId,
        key: Option<WriteWaiterKey>,
    ) -> (bool, bool) {
        let had_grant = self.grants.release(endpoint, key);

        (had_grant, had_grant && self.wakeup.is_requested())
    }

    pub(in crate::output) fn release_reservation(&self, endpoint: EndpointId) -> bool {
        self.occupancy.release_reservation(endpoint)
    }

    pub(in crate::output) fn has_waiting_writers(
        &self,
        endpoints: &EndpointTable,
        except: Option<EndpointId>,
        storage: &RefCell<OrderedStorage>,
        queued_bytes: impl FnOnce() -> usize,
    ) -> bool {
        !self.grants.is_in_turn() && self.wakeup.is_requested() && {
            let queued_bytes = queued_bytes();
            let limit = storage.borrow().reservation_limit(queued_bytes);

            endpoints.needs_capacity(except, limit)
        }
    }

    pub(in crate::output) fn has_delivery_capacity(
        &self,
        endpoints: &EndpointTable,
        storage: &RefCell<OrderedStorage>,
        queued_bytes: usize,
    ) -> bool {
        !self.is_blocked_for_write()
            && !self.has_waiting_writers(endpoints, None, storage, || queued_bytes)
    }

    pub(in crate::output) fn has_capacity(
        &self,
        storage: &RefCell<OrderedStorage>,
        queued_bytes: usize,
    ) -> bool {
        !self.is_blocked_for_write()
            && self.grants.permits_write()
            && storage.borrow().has_capacity(queued_bytes)
    }

    pub(in crate::output) fn can_resume(
        &self,
        storage: &RefCell<OrderedStorage>,
        endpoints: &EndpointTable,
        queued_bytes: usize,
        endpoint: EndpointId,
    ) -> bool {
        self.has_capacity(storage, queued_bytes)
            && !self.has_waiting_writers(endpoints, Some(endpoint), storage, || queued_bytes)
    }

    pub(in crate::output) fn can_forward(
        &self,
        storage: &RefCell<OrderedStorage>,
        endpoints: &EndpointTable,
        queued_bytes: usize,
        endpoint: EndpointId,
        size: usize,
    ) -> bool {
        if self.is_blocked_for_write()
            || self.has_waiting_writers(endpoints, None, storage, || queued_bytes)
        {
            return false;
        }

        if storage.borrow().can_forward(queued_bytes, size) {
            return true;
        }

        if size <= storage.borrow().reservation_limit(queued_bytes)
            && (self.grants.is_in_turn() || self.has_capacity(storage, queued_bytes))
        {
            self.occupancy.reserve(endpoint, size);
        }

        false
    }

    pub(in crate::output) fn request_capacity(
        &self,
        driver: &D,
        in_flight: bool,
        has_ended: bool,
        on_retry: impl FnOnce() + 'static,
    ) {
        if has_ended {
            return;
        }

        self.wakeup
            .request(&self.grants, driver, in_flight, on_retry);
    }

    pub(in crate::output) fn update_delivery_retry(
        &self,
        waiting: bool,
        driver: &D,
        on_retry: impl FnOnce() + 'static,
    ) {
        self.wakeup
            .update_delivery(waiting, &self.grants, driver, on_retry);
    }

    pub(in crate::output) fn refresh_capacity(
        &self,
        dispatch_waiting: bool,
        endpoints: &EndpointTable,
    ) {
        if self.wakeup.is_requested()
            && !dispatch_waiting
            && !endpoints.needs_capacity(None, usize::MAX)
        {
            self.wakeup.finish_request(&self.grants);
        }
    }
}
