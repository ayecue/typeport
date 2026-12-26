use typecast_stream::OutboundRecord;

use super::TransportWriter;
use crate::definition::{ErrorCode, Role};
use crate::driver::{CompletionMode, Driver};
use crate::endpoint::EndpointTable;
use crate::keys::EndpointId;
use crate::lifecycle::Teardown;

impl<D: Driver> TransportWriter<D> {
    pub(crate) fn tracks_submission(&self, sequence: u64) -> bool {
        D::COMPLETION == CompletionMode::Tracked && self.submission.matches_sequence(sequence)
    }

    pub(crate) fn can_submit(&self, driver: &D, has_ended: bool) -> bool {
        !self.capacity.is_record_waiting() && self.submission.can_submit(driver, has_ended)
    }

    pub(crate) fn resume_record(&self) {
        self.capacity.resume_record();
    }

    #[cfg(feature = "security")]
    pub(crate) fn can_submit_handshake(
        &self,
        driver: &D,
        bytes: usize,
        on_retry: impl FnOnce() + 'static,
    ) -> bool {
        if driver
            .record_capacity()
            .is_some_and(|capacity| capacity.requires_wait(bytes))
        {
            self.capacity.wait_for_record(driver, on_retry);

            return false;
        }

        true
    }

    pub(crate) fn submit(
        &self,
        driver: &D,
        record: OutboundRecord,
        endpoints: &EndpointTable,
        on_fail: impl FnOnce(ErrorCode),
        teardown: &mut Teardown,
    ) {
        self.submission.submit(
            driver,
            record,
            |teardown| self.complete(endpoints, teardown),
            on_fail,
            teardown,
            self.observer.as_deref(),
        );
    }

    pub(crate) fn complete_write(
        &self,
        sequence: u64,
        endpoints: &EndpointTable,
        teardown: &mut Teardown,
    ) -> Result<bool, ErrorCode> {
        if !self.submission.accept_completion(sequence)? {
            return Ok(false);
        }

        self.complete(endpoints, teardown);

        Ok(true)
    }

    fn complete(&self, endpoints: &EndpointTable, teardown: &mut Teardown) {
        if let Some(observer) = &self.observer {
            observer.publish(crate::TransportFact::Completed);
        }

        self.submission.complete(&self.storage, endpoints, teardown);
        teardown.run(|| self.drains.wake_all());
    }

    pub(crate) fn track_write(
        &self,
        id: EndpointId,
        role: Role,
        channel: u32,
        endpoints: &EndpointTable,
    ) {
        self.submission
            .track_write(id, role, channel, &self.storage, endpoints, || {
                self.drains.wake_all();
            });
    }
}
