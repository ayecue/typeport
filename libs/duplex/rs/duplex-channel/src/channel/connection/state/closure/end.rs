use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use crate::channel::connection::ConnectionContext;
use crate::channel::connection::state::{ConnectionHandler, ConnectionState};
use crate::channel::session::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionEnd {
    pub(in crate::channel::connection) reason: ErrorCode,
}

impl ConnectionEnd {
    #[must_use]
    pub fn reason(&self) -> ErrorCode {
        self.reason
    }
}

impl From<ConnectionEnd> for ConnectionState {
    fn from(final_state: ConnectionEnd) -> Self {
        Self::End(final_state)
    }
}

impl ConnectionHandler for ConnectionEnd {
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error> {
        Err(Error::ChannelEnd(self.reason))
    }

    fn close(self, _: ErrorCode, _: bool, _: &mut ConnectionContext) -> ConnectionState {
        self.into()
    }

    fn reason(&self) -> Option<ErrorCode> {
        Some(self.reason)
    }
}
