use super::{ConnectionContext, ConnectionHandler, ConnectionState, VersionRefusal};
use crate::connection_id::ConnectionId;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::migration::Session;
use crate::protocol::Protocol;

pub struct ConnectionFailure<Pr: Protocol> {
    pub(crate) reason: ErrorCode,
    pub(crate) refusal: Option<Pr::Refusal>,
    pub(crate) version_refusal: Option<VersionRefusal>,
}

impl<Pr: Protocol> Clone for ConnectionFailure<Pr> {
    fn clone(&self) -> Self {
        Self {
            reason: self.reason,
            refusal: self.refusal.clone(),
            version_refusal: self.version_refusal.clone(),
        }
    }
}

impl<Pr: Protocol> ConnectionFailure<Pr> {
    #[must_use]
    pub fn reason(&self) -> ErrorCode {
        self.reason
    }

    #[must_use]
    pub fn refusal(&self) -> Option<&Pr::Refusal> {
        self.refusal.as_ref()
    }

    #[must_use]
    pub fn version_refusal(&self) -> Option<&VersionRefusal> {
        self.version_refusal.as_ref()
    }
}

impl<Pr: Protocol> From<ConnectionFailure<Pr>> for ConnectionState<Pr> {
    fn from(failure: ConnectionFailure<Pr>) -> Self {
        Self::Failure(failure)
    }
}

impl<Pr: Protocol> ConnectionHandler<Pr> for ConnectionFailure<Pr> {
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error> {
        Err(Error::ChannelEnd(self.reason))
    }

    fn close(self, _: ErrorCode, _: bool, _: &mut ConnectionContext<Pr>) -> ConnectionState<Pr> {
        self.into()
    }

    fn reason(&self) -> Option<ErrorCode> {
        Some(self.reason)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionEnd {
    pub(crate) reason: ErrorCode,
}

impl ConnectionEnd {
    #[must_use]
    pub fn reason(&self) -> ErrorCode {
        self.reason
    }
}

impl<Pr: Protocol> From<ConnectionEnd> for ConnectionState<Pr> {
    fn from(final_state: ConnectionEnd) -> Self {
        Self::End(final_state)
    }
}

impl<Pr: Protocol> ConnectionHandler<Pr> for ConnectionEnd {
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error> {
        Err(Error::ChannelEnd(self.reason))
    }

    fn close(self, _: ErrorCode, _: bool, _: &mut ConnectionContext<Pr>) -> ConnectionState<Pr> {
        self.into()
    }

    fn reason(&self) -> Option<ErrorCode> {
        Some(self.reason)
    }
}
