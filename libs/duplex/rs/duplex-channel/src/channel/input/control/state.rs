use std::cell::Cell;

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;

use super::close::PendingClose;
use super::retirement::RetirementGuard;

#[derive(Default)]
pub(in crate::channel) struct ControlInput {
    next_token: Cell<u64>,
    remote_close: Cell<Option<PendingClose>>,
    teardown_depth: Cell<u32>,
}

impl ControlInput {
    pub(in crate::channel) fn remote_close(&self) -> Option<ErrorCode> {
        self.remote_close.get().map(|close| close.reason)
    }

    pub(in crate::channel) fn is_closing(&self) -> bool {
        self.remote_close.get().is_some()
    }

    pub(in crate::channel) fn is_retiring(&self) -> bool {
        self.teardown_depth.get() > 0
    }

    pub(in crate::channel) fn enter_retirement(&self) -> RetirementGuard<'_> {
        RetirementGuard::enter(&self.teardown_depth)
    }

    pub(in crate::channel) fn record_remote_close(
        &self,
        connection: ConnectionId,
        generation: u64,
        reason: ErrorCode,
    ) -> u64 {
        let token = self.next_token.get().wrapping_add(1);

        self.next_token.set(token);
        self.remote_close.set(Some(PendingClose {
            token,
            connection,
            generation,
            reason,
        }));

        token
    }

    pub(in crate::channel) fn take_remote_close(&self, token: u64) -> Option<PendingClose> {
        let close = self.remote_close.get()?;

        if close.token != token {
            return None;
        }

        self.remote_close.take()
    }

    pub(in crate::channel) fn clear_remote_close(&self) {
        self.remote_close.take();
    }
}
