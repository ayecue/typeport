use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;

use super::{ConnectionFailure, ConnectionHandler, ConnectionState};
use crate::channel::connection::{ConnectionContext, Effect};
use crate::channel::session::Session;
use crate::endpoint::RoleDetail;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionInit {
    pub(in crate::channel::connection) id: u32,
}

impl ConnectionInit {
    #[must_use]
    pub fn id(&self) -> u32 {
        self.id
    }

    pub(in crate::channel::connection) fn fail(
        reason: ErrorCode,
        close_connection: Option<ConnectionId>,
        detail: RoleDetail,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        let attempt = context.end_session();

        context.emit(Effect::End {
            connection: close_connection,
            reason,
            notify_remote: close_connection.is_some(),
            final_close: true,
        });
        context.emit(Effect::Close(reason));

        context.enter_attempt(ConnectionFailure { reason, detail }.into(), attempt)
    }
}

impl From<ConnectionInit> for ConnectionState {
    fn from(init: ConnectionInit) -> Self {
        Self::Init(init)
    }
}

impl ConnectionHandler for ConnectionInit {
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error> {
        Ok(None)
    }
}
