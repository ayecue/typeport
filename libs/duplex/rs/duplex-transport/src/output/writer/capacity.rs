use super::TransportWriter;
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::keys::{EndpointId, WriteWaiterKey};
use crate::lifecycle::Teardown;
use crate::output::CapacitySchedule;

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn release_writer(
        &self,
        id: EndpointId,
        dispatch_waiting: bool,
        endpoints: &EndpointTable,
        defer_capacity: impl FnOnce(),
    ) {
        let (_, should_defer) = self.capacity.release_write_grant(id, None);
        let had_reservation = self.capacity.release_reservation(id);
        let mut teardown = Teardown::default();

        self.submission.remove_receipt(id);
        if should_defer || had_reservation {
            teardown.run(defer_capacity);
        }

        teardown.run(|| self.refresh_capacity(dispatch_waiting, endpoints));
        teardown.finish();
    }

    pub(crate) fn grant_write(&self, endpoint: EndpointId, key: WriteWaiterKey) {
        self.capacity.grant_write(endpoint, key);
    }

    pub(crate) fn release_write_grant(
        &self,
        endpoint: EndpointId,
        key: Option<WriteWaiterKey>,
        defer_capacity: impl FnOnce(),
    ) -> bool {
        let (had_grant, should_defer) = self.capacity.release_write_grant(endpoint, key);

        if should_defer {
            defer_capacity();
        }

        had_grant
    }

    pub(crate) fn has_waiting_writers(
        &self,
        endpoints: &EndpointTable,
        except: Option<EndpointId>,
        driver: &D,
    ) -> bool {
        self.capacity
            .has_waiting_writers(endpoints, except, &self.storage, || {
                self.driver_bytes(driver)
            })
    }

    pub(crate) fn can_resume(
        &self,
        endpoints: &EndpointTable,
        queued_bytes: usize,
        endpoint: EndpointId,
    ) -> bool {
        self.capacity
            .can_resume(&self.storage, endpoints, queued_bytes, endpoint)
    }

    pub(crate) fn can_forward(
        &self,
        endpoints: &EndpointTable,
        queued_bytes: usize,
        endpoint: EndpointId,
        size: usize,
    ) -> bool {
        self.capacity
            .can_forward(&self.storage, endpoints, queued_bytes, endpoint, size)
    }

    pub(crate) fn has_capacity(&self, queued_bytes: usize) -> bool {
        self.capacity.has_capacity(&self.storage, queued_bytes)
    }

    pub(crate) fn request_capacity(
        &self,
        driver: &D,
        has_ended: bool,
        on_retry: impl FnOnce() + 'static,
    ) {
        if !has_ended
            && !self.capacity.is_capacity_requested()
            && let Some(observer) = &self.observer
        {
            observer.publish(crate::TransportFact::CapacityRequested);
        }

        self.capacity
            .request_capacity(driver, self.submission.is_in_flight(), has_ended, on_retry);
    }

    pub(crate) fn begin_capacity_retry(&self) -> bool {
        self.capacity.begin_retry()
    }

    pub(crate) fn refresh_capacity(&self, dispatch_waiting: bool, endpoints: &EndpointTable) {
        self.capacity.refresh_capacity(dispatch_waiting, endpoints);
        self.drains.wake_all();
    }

    pub(crate) fn notify_capacity(
        &self,
        endpoints: &EndpointTable,
        schedule: &impl CapacitySchedule,
    ) {
        self.capacity
            .notify_capacity(&self.storage, endpoints, schedule);
    }
}
