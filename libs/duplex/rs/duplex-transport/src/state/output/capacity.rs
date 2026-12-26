use duplex_scheduler::Scheduler;

use crate::driver::Driver;
use crate::keys::{EndpointId, WriteWaiterKey};
use crate::output::{CapacitySchedule, FlushScheduleTarget};
use crate::state::TransportState;

impl<D: Driver> TransportState<D> {
    pub(crate) fn grant_write(&self, endpoint: EndpointId, key: WriteWaiterKey) {
        self.writer.grant_write(endpoint, key);
    }

    pub(crate) fn release_write_grant(
        &self,
        endpoint: EndpointId,
        key: Option<WriteWaiterKey>,
    ) -> bool {
        self.writer
            .release_write_grant(endpoint, key, || self.defer_capacity())
    }

    pub(crate) fn has_waiting_writers(&self, except: Option<EndpointId>) -> bool {
        self.writer
            .has_waiting_writers(&self.endpoints, except, &self.driver)
    }

    pub(crate) fn can_resume_item(&self, endpoint: EndpointId) -> bool {
        self.permits_output()
            && self
                .writer
                .can_resume(&self.endpoints, self.driver.queued_bytes(), endpoint)
    }

    pub(crate) fn can_resume(&self, endpoint: EndpointId) -> bool {
        self.permits_output()
            && self.writer.can_resume(
                &self.endpoints,
                self.writer.driver_bytes(&self.driver),
                endpoint,
            )
    }

    pub(crate) fn can_forward(&self, endpoint: EndpointId, size: usize) -> bool {
        if !self.permits_output() {
            return false;
        }

        // Reading driver pressure can detach the relay before it reserves capacity.
        let queued_bytes = self.writer.driver_bytes(&self.driver);

        self.reason().is_none()
            && self.resolve_endpoint(endpoint).is_some()
            && self
                .writer
                .can_forward(&self.endpoints, queued_bytes, endpoint, size)
    }

    pub(crate) fn has_item_capacity(&self) -> bool {
        self.permits_output() && self.writer.has_capacity(self.driver.queued_bytes())
    }

    pub(crate) fn has_capacity(&self) -> bool {
        self.permits_output()
            && self
                .writer
                .has_capacity(self.writer.driver_bytes(&self.driver))
    }

    pub(crate) fn request_capacity(&self) {
        if !self.permits_output() {
            return;
        }

        self.writer.request_capacity(
            &self.driver,
            self.reason().is_some(),
            self.create_capacity_retry(),
        );
    }

    pub(crate) fn refresh_capacity(&self) {
        self.writer
            .refresh_capacity(self.dispatch.is_waiting_for_capacity(), &self.endpoints);
    }

    pub(super) fn notify_capacity(&self) {
        self.writer.notify_capacity(&self.endpoints, self);
    }

    pub(in crate::state) fn defer_capacity(&self) {
        let transport = self.downgrade();

        self.driver.scheduler().defer(Box::new(move || {
            if let Some(transport) = transport.upgrade() {
                transport.notify_capacity();
            }
        }));
    }
}

impl<D: Driver> CapacitySchedule for TransportState<D> {
    fn driver_bytes(&self) -> usize {
        self.writer.driver_bytes(&self.driver)
    }

    fn request_capacity(&self) {
        self.request_capacity();
    }

    fn resume_dispatch(&self) {
        self.resume_dispatch();
    }

    fn refresh_capacity(&self) {
        self.refresh_capacity();
    }

    fn defer_capacity(&self) {
        self.defer_capacity();
    }
}
