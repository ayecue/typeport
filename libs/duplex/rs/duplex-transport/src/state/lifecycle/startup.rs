use duplex_core::SecurityLevel;

#[cfg(feature = "security")]
use crate::definition::ErrorCode;
use crate::driver::Driver;
use crate::lifecycle::Teardown;
#[cfg(feature = "security")]
use crate::output::FlushScheduleTarget;
use crate::state::TransportState;
#[cfg(feature = "security")]
use crate::{FailureCategory, Security};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::state) enum Startup {
    Ready,
    InFlight,
    SecurityHandshake,
    Active,
}

impl<D: Driver> TransportState<D> {
    #[cfg(feature = "security")]
    pub(crate) fn configure_security(&self, security: &Security) {
        self.security.configure(security);
    }

    #[cfg(feature = "security")]
    pub(crate) fn prepare_security(&self, security: Security) -> Result<(), crate::StartError> {
        match self.security.install(security) {
            Ok(Some(first)) => self.security.store_pending_handshake(first),
            Ok(None) => {}
            Err(()) => {
                self.finish(ErrorCode::Insecure, Some(FailureCategory::Security));

                return Err(crate::StartError(ErrorCode::Insecure));
            }
        }

        Ok(())
    }

    pub(crate) fn begin_start(&self) {
        self.startup.set(Startup::InFlight);
    }

    pub(crate) fn finish_start(&self) {
        if self.reason().is_some() {
            return;
        }

        self.startup.set(Startup::SecurityHandshake);
        self.resume_writes();
    }

    pub(in crate::state) fn activate(&self, teardown: &mut Teardown) {
        self.startup.set(Startup::Active);
        for endpoint in self.endpoints() {
            teardown.run(|| endpoint.start());
            teardown.run(|| drop(endpoint));
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.startup.get() == Startup::Active && self.reason().is_none()
    }

    #[cfg(feature = "security")]
    pub(in crate::state) fn resume_handshake(&self) {
        let mut teardown = Teardown::default();
        let mut later = Teardown::default();

        later.run(|| {
            while self
                .writer
                .can_submit(&self.driver, self.reason().is_some())
                && self.reason().is_none()
                && let Some(bytes) = self.security.pending_handshake_size()
                && self.writer.can_submit_handshake(
                    &self.driver,
                    bytes,
                    self.create_capacity_retry(),
                )
                && let Some(batch) = self.security.take_pending_handshake()
            {
                self.writer.submit(
                    &self.driver,
                    batch,
                    &self.endpoints,
                    |reason| self.end(reason),
                    &mut teardown,
                );
            }
        });
        teardown.absorb(later);
        teardown.finish();
    }

    pub(crate) fn matches_security(&self, level: SecurityLevel, requires_signature: bool) -> bool {
        self.security.matches(level, requires_signature)
    }
}
