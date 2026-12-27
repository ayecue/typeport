use std::cell::Cell;

use duplex_core::{ConnectionId, ErrorCode};

#[derive(Default)]
pub(crate) struct RelayClose {
    connection: Cell<Option<ConnectionId>>,
    close_reason: Cell<Option<ErrorCode>>,
    pending_close: Cell<Option<ConnectionId>>,
    is_closed: Cell<bool>,
}

impl RelayClose {
    pub(crate) fn connection(&self) -> Option<ConnectionId> {
        self.connection.get()
    }

    pub(crate) fn set_connection(&self, connection: Option<ConnectionId>) {
        self.connection.set(connection);
    }

    pub(crate) fn take_connection(&self) -> Option<ConnectionId> {
        self.connection.take()
    }

    pub(crate) fn close_reason(&self) -> Option<ErrorCode> {
        self.close_reason.get()
    }

    pub(crate) fn begin_close(&self, reason: ErrorCode) -> bool {
        if self.close_reason.get().is_none() {
            self.close_reason.set(Some(reason));

            return true;
        }

        false
    }

    pub(crate) fn has_pending_close(&self) -> bool {
        self.pending_close.get().is_some()
    }

    pub(crate) fn begin_remote_close(&self) -> Option<ConnectionId> {
        let connection = self.connection.take()?;

        self.pending_close.set(Some(connection));

        Some(connection)
    }

    pub(crate) fn take_pending_close(&self) -> Option<ConnectionId> {
        self.pending_close.take()
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.is_closed.get()
    }

    pub(crate) fn finish_close(&self) {
        self.is_closed.set(true);
    }
}

#[cfg(test)]
#[path = "tests/close.rs"]
mod tests;
