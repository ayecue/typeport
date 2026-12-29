use duplex_core::ErrorCode;

use super::state::ConnectionHandler;
use super::{ConnectionActive, ConnectionContext, ConnectionState};
use crate::endpoint::Continuation;

impl Continuation {
    /// Ends a session that its peer closed or that timed out. This runs under the lifecycle
    /// borrow, so it applies the value read during attachment and never calls the policy.
    pub(super) fn end_session(
        self,
        active: ConnectionActive,
        reason: ErrorCode,
        notify_remote: bool,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        match self {
            Self::Close => active.close(reason, notify_remote, context),
            Self::Restart => active.restart(reason, notify_remote, context),
        }
    }
}
