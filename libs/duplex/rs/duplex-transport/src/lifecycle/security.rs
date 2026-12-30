use std::cell::Cell;
#[cfg(feature = "security")]
use std::cell::RefCell;

use duplex_core::SecurityLevel;
use typecast_stream::{OutboundPool, OutboundRecord, Record};

#[cfg(feature = "security")]
use crate::security::{ReceiveOutcome, SecureSession, Security, SecuritySession};

#[cfg(feature = "security")]
pub(crate) enum InboundSecurity {
    Batch(Record),
    Handshake(Option<Vec<u8>>),
    Failure,
}

#[derive(Default)]
pub(crate) struct TransportSecurity {
    #[cfg(feature = "security")]
    secure: RefCell<Option<SecureSession>>,
    // The peer can reply before the driver acknowledges our previous handshake message.
    #[cfg(feature = "security")]
    pending_handshake: RefCell<Option<OutboundRecord>>,
    level: Cell<SecurityLevel>,
    signs_batches: Cell<bool>,
    /// Not authenticated: use it only to report the failure.
    peer_core: Cell<Option<u8>>,
}

impl TransportSecurity {
    #[cfg_attr(not(feature = "security"), expect(clippy::unused_self))]
    pub(crate) fn batch_capacity(&self, capacity: crate::RecordCapacity) -> crate::RecordCapacity {
        #[cfg(feature = "security")]
        if self.level.get() != SecurityLevel::None {
            return capacity.reserve(Security::batch_overhead(self.signs_batches.get()));
        }

        capacity
    }

    #[cfg(feature = "security")]
    pub(crate) fn configure(&self, security: &Security) {
        self.level.set(security.level());
        self.signs_batches.set(security.signs_batches());
    }

    #[cfg(feature = "security")]
    pub(crate) fn install(&self, security: Security) -> Result<Option<Vec<u8>>, ()> {
        self.configure(&security);

        match SecureSession::new(security) {
            Ok((secure, first)) => {
                *self.secure.borrow_mut() = Some(secure);

                Ok(first)
            }
            Err(_) => Err(()),
        }
    }

    #[cfg(feature = "security")]
    pub(crate) fn store_pending_handshake(&self, bytes: Vec<u8>) {
        self.pending_handshake
            .replace(Some(OutboundRecord::from(bytes)));
    }

    #[cfg(feature = "security")]
    pub(crate) fn pending_handshake_size(&self) -> Option<usize> {
        self.pending_handshake
            .borrow()
            .as_ref()
            .map(OutboundRecord::len)
    }

    #[cfg(feature = "security")]
    pub(crate) fn take_pending_handshake(&self) -> Option<OutboundRecord> {
        self.pending_handshake.take()
    }

    pub(crate) fn peer_core(&self) -> Option<u8> {
        self.peer_core.get()
    }

    pub(crate) fn matches(&self, level: SecurityLevel, requires_signature: bool) -> bool {
        self.level.get() >= level && (!requires_signature || self.signs_batches.get())
    }

    #[cfg_attr(
        not(feature = "security"),
        expect(
            clippy::unused_self,
            reason = "without the security feature there is no security to apply"
        )
    )]
    pub(crate) fn can_send(&self) -> bool {
        #[cfg(feature = "security")]
        {
            // The session can be ready before the driver accepts the final reply.
            let Ok(session) = self.secure.try_borrow() else {
                return false;
            };

            if let Some(secure) = &*session {
                return SecuritySession::is_ready(secure)
                    && self.pending_handshake.borrow().is_none();
            }
        }

        true
    }

    #[cfg_attr(
        not(feature = "security"),
        expect(
            clippy::unused_self,
            clippy::unnecessary_wraps,
            reason = "without the security feature there is no security to apply"
        )
    )]
    pub(crate) fn seal_outbound(
        &self,
        pool: &std::rc::Rc<OutboundPool>,
        #[cfg_attr(
            not(feature = "security"),
            expect(unused_mut, reason = "only sealing changes the batch")
        )]
        mut bytes: Vec<u8>,
        start: usize,
    ) -> Option<OutboundRecord> {
        #[cfg(feature = "security")]
        if let Some(secure) = &mut *self.secure.borrow_mut()
            && SecuritySession::seal(secure, &mut bytes, start).is_none()
        {
            pool.release(bytes);

            return None;
        }

        Some(OutboundRecord::new(bytes, start, pool))
    }

    #[cfg(feature = "security")]
    pub(crate) fn open_inbound(&self, batch: Record) -> InboundSecurity {
        let payload = match &mut *self.secure.borrow_mut() {
            Some(secure) => SecuritySession::receive(secure, batch.as_slice()),
            None => return InboundSecurity::Batch(batch),
        };

        match payload {
            ReceiveOutcome::Batch(batch) => InboundSecurity::Batch(batch.into()),
            ReceiveOutcome::Reply(reply) => InboundSecurity::Handshake(Some(reply)),
            ReceiveOutcome::NoOutput => InboundSecurity::Handshake(None),
            ReceiveOutcome::Failure => {
                self.peer_core
                    .set(SecureSession::find_foreign_core(batch.as_slice()));

                InboundSecurity::Failure
            }
        }
    }

    #[cfg(not(feature = "security"))]
    #[expect(
        clippy::unused_self,
        reason = "without the security feature there is no security to apply"
    )]
    pub(crate) fn open_inbound(&self, batch: Record) -> Record {
        batch
    }
}
