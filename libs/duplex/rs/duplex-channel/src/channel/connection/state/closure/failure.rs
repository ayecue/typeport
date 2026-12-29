use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use crate::channel::connection::ConnectionContext;
use crate::channel::connection::state::{ConnectionHandler, ConnectionState};
use crate::channel::session::Session;
use crate::endpoint::RoleDetail;

#[derive(Clone)]
pub struct ConnectionFailure {
    pub(in crate::channel::connection) reason: ErrorCode,
    pub(in crate::channel::connection) detail: RoleDetail,
}

impl ConnectionFailure {
    #[must_use]
    pub fn reason(&self) -> ErrorCode {
        self.reason
    }

    /// The value the local role attached to this failure, if it has type `T`.
    #[must_use]
    pub fn detail<T: 'static>(&self) -> Option<&T> {
        self.detail.downcast()
    }
}

impl From<ConnectionFailure> for ConnectionState {
    fn from(failure: ConnectionFailure) -> Self {
        Self::Failure(failure)
    }
}

impl ConnectionHandler for ConnectionFailure {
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
