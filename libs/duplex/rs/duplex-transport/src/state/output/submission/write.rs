use crate::FailureCategory;
use crate::definition::{ErrorCode, Role};
use crate::driver::Driver;
use crate::error::Error;
use crate::keys::EndpointId;
use crate::lifecycle::Teardown;
use crate::monitoring::TransportFact;
use crate::output::{Drain, FlushScheduleTarget};
use crate::state::TransportState;
use crate::state::lifecycle::Startup;

impl<D: Driver> TransportState<D> {
    pub(in crate::state::output) fn permits_output(&self) -> bool {
        self.startup.get() != Startup::Ready && self.security.can_send()
    }

    pub(in crate::state::output) fn check_output(&self) -> Result<(), Error> {
        if let Some(reason) = self.reason() {
            return Err(Error::ChannelEnd(reason));
        }

        if !self.permits_output() {
            return Err(Error::Rejection(ErrorCode::Overload));
        }

        Ok(())
    }

    pub(crate) fn drain(&self) -> Drain<'_> {
        self.writer.drain()
    }

    pub(crate) fn wake_drains(&self) {
        self.writer.wake_drains();
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.is_active() && self.writer.is_idle()
    }

    pub(crate) fn complete_write(&self, sequence: u64) {
        let mut teardown = Teardown::default();

        match self
            .writer
            .complete_write(sequence, &self.endpoints, &mut teardown)
        {
            Ok(true) if self.reason().is_none() => teardown.run(|| self.resume_writes()),
            Ok(_) => {}
            Err(reason) => teardown.run(|| self.end(reason)),
        }

        teardown.finish();
    }

    pub(crate) fn fail_write(&self, sequence: u64, failure: FailureCategory) {
        if self.reason().is_none() && self.writer.tracks_submission(sequence) {
            let mut teardown = Teardown::default();

            if failure == FailureCategory::Write {
                teardown.run(|| self.record(|| TransportFact::WriteFailure));
            }

            teardown.run(|| self.finish(ErrorCode::ConnectionLoss, Some(failure)));
            teardown.finish();
        }
    }

    pub(crate) fn resume_writes(&self) {
        if self.startup.get() == Startup::Ready || self.reason().is_some() {
            return;
        }

        self.writer.resume_record();

        let mut teardown = Teardown::default();

        #[cfg(feature = "security")]
        teardown.run(|| self.resume_handshake());

        let activate = self.startup.get() == Startup::SecurityHandshake
            && self.reason().is_none()
            && self.security.can_send();

        if activate {
            self.activate(&mut teardown);
        }

        if self.writer.has_ready_output() {
            teardown.run(|| self.flush());
        }

        if self.reason().is_none() && self.permits_output() {
            teardown.run(|| self.notify_capacity());
        }

        if activate {
            teardown.run(|| self.wake_drains());
        }

        teardown.finish();
    }

    pub(crate) fn track_write(&self, id: EndpointId, role: Role, channel: u32) {
        if self.reason().is_some() {
            return;
        }

        self.writer.track_write(id, role, channel, &self.endpoints);
    }
}

impl<D: Driver> FlushScheduleTarget for TransportState<D> {
    fn has_ended(&self) -> bool {
        self.reason().is_some()
    }

    fn finish(&self, reason: ErrorCode, failure: Option<FailureCategory>) {
        self.finish(reason, failure);
    }

    fn schedule_delivery(&self, allow_flush: bool) {
        self.schedule_delivery(allow_flush);
    }

    fn create_capacity_retry(&self) -> impl FnOnce() + 'static {
        let transport = self.downgrade();

        move || {
            if let Some(state) = transport.upgrade() {
                if state.writer.begin_capacity_retry() {
                    state.resume_writes();
                } else {
                    state.notify_capacity();
                }
            }
        }
    }

    fn defer_capacity(&self) {
        self.defer_capacity();
    }

    fn defer_flush(&self) {
        self.defer_flush();
    }
}
