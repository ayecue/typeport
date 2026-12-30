use typecast_stream::Record;

use super::lifecycle::Startup;
use crate::driver::Driver;
#[cfg(feature = "security")]
use crate::lifecycle::{InboundSecurity, Teardown};
use crate::monitoring::TransportFact;
use crate::state::TransportState;
#[cfg(feature = "security")]
use crate::{ErrorCode, FailureCategory};

impl<D: Driver> TransportState<D> {
    pub(crate) fn pause_reads(&self) {
        if !self.input.is_paused() {
            self.record(|| TransportFact::ReadPause);
        }

        self.input.pause_reads(&self.driver);
    }

    pub(crate) fn resume_reads(&self) {
        self.input.resume_reads(&self.driver);
    }

    pub(crate) fn reject_slice(&self) {
        self.record(|| TransportFact::MalformedSlice);
    }

    pub(crate) fn receive(&self, batch: Record) {
        if self.reason().is_some() || self.startup.get() == Startup::Ready {
            return;
        }

        self.record(|| TransportFact::Received(batch.as_slice().len()));

        #[cfg(feature = "security")]
        let inbound_security = self.security.open_inbound(batch);

        #[cfg(feature = "security")]
        if self.reason().is_some() {
            return;
        }

        #[cfg(feature = "security")]
        let batch = match inbound_security {
            InboundSecurity::Batch(batch) => batch,
            InboundSecurity::Handshake(reply) => {
                if let Some(reply) = reply {
                    self.security.store_pending_handshake(reply);
                }

                let mut teardown = Teardown::default();

                teardown.run(|| self.resume_writes());
                teardown.run(|| self.flush_all());
                teardown.finish();

                return;
            }
            InboundSecurity::Failure => {
                let reason = if self.security.peer_core().is_some() {
                    ErrorCode::VersionMismatch
                } else {
                    ErrorCode::Insecure
                };

                self.finish(reason, Some(FailureCategory::Security));

                return;
            }
        };

        #[cfg(not(feature = "security"))]
        let batch = self.security.open_inbound(batch);

        self.input.receive(&batch, &self.endpoints, &self.hub, self);
    }
}
