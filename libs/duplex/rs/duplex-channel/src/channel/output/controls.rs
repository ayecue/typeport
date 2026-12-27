use std::cell::{Cell, RefCell};

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Driver;
use duplex_transport::endpoint::{EndpointTransport, WritePermit};
use duplex_transport::frame::Control;

#[derive(Default)]
pub(in crate::channel) struct ControlOutput {
    open: Cell<Option<u64>>,
    handshake: RefCell<Option<(Option<u64>, Control)>>,
    handshake_revision: Cell<u64>,
    close: Cell<Option<(ConnectionId, ErrorCode)>>,
}

impl ControlOutput {
    pub(in crate::channel) fn handshake_state(
        &self,
        phase: duplex_transport::HandshakeState,
    ) -> Result<duplex_transport::HandshakeState, duplex_transport::Busy> {
        use duplex_transport::HandshakeState;

        if matches!(phase, HandshakeState::InFlight | HandshakeState::Idle)
            && self
                .handshake
                .try_borrow()
                .map_err(|_| duplex_transport::Busy)?
                .is_some()
        {
            return Ok(HandshakeState::Processing);
        }

        Ok(phase)
    }

    pub(in crate::channel) fn has_pending(&self) -> bool {
        self.close.get().is_some() || self.open.get().is_some() || self.handshake.borrow().is_some()
    }

    pub(in crate::channel) fn take_handshake(&self) -> Option<(Option<u64>, Control)> {
        self.handshake.take()
    }

    pub(in crate::channel) fn reserve_handshake<'a, D: Driver>(
        &self,
        attempt: Option<u64>,
        control: Control,
        transport: &'a EndpointTransport<D>,
    ) -> Option<(Control, WritePermit<'a, D>)> {
        // A driver can deliver a repeat or supersede this control during the capacity check.
        let revision = self.handshake_revision.get().wrapping_add(1);
        let replaces_retry = self.handshake.replace(Some((attempt, control))).is_some();

        self.handshake_revision.set(revision);

        let permit = transport.reserve_next();

        if self.handshake_revision.get() != revision || self.handshake.borrow().is_none() {
            return None;
        }

        let Some(permit) = permit else {
            transport.request_capacity();

            return None;
        };

        let (_, control) = self.take_handshake()?;

        if replaces_retry {
            transport.refresh_capacity();
        }

        Some((control, permit))
    }

    pub(in crate::channel) fn has_pending_handshake(&self) -> bool {
        self.handshake.borrow().is_some()
    }

    pub(in crate::channel) fn take_open(&self) -> Option<u64> {
        self.open.take()
    }

    pub(in crate::channel) fn store_open(&self, epoch: u64) {
        self.open.set(Some(epoch));
    }

    pub(in crate::channel) fn clear_open(&self) {
        self.open.take();
    }

    pub(in crate::channel) fn take_close(&self) -> Option<(ConnectionId, ErrorCode)> {
        self.close.take()
    }

    pub(in crate::channel) fn store_close(&self, connection: ConnectionId, reason: ErrorCode) {
        self.close.set(Some((connection, reason)));
    }

    pub(in crate::channel) fn has_pending_close(&self) -> bool {
        self.close.get().is_some()
    }

    pub(in crate::channel) fn clear_handshake(&self) {
        self.handshake.take();
    }
}
