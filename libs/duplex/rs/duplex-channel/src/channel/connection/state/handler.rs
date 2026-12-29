use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::frame::Control;

use super::ConnectionState;
use crate::channel::connection::ConnectionContext;
use crate::channel::session::Session;

pub(in crate::channel::connection) trait ConnectionHandler:
    Sized + Into<ConnectionState>
{
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error>;

    fn handle_control(
        self,
        _control: Control,
        _connection: Option<ConnectionId>,
        _context: &mut ConnectionContext,
    ) -> ConnectionState {
        self.into()
    }

    fn handle_check(self, _context: &mut ConnectionContext) -> ConnectionState {
        self.into()
    }

    fn close(
        self,
        reason: ErrorCode,
        _notify_remote: bool,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        context.close(None, reason, false)
    }

    fn reason(&self) -> Option<ErrorCode> {
        None
    }
}
