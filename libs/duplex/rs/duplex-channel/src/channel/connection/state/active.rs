use duplex_core::ConnectionId;
use duplex_core::definition::{ErrorCode, Version};
use duplex_transport::Error;
use duplex_transport::frame::Control;

use super::{ConnectionEnd, ConnectionHandler, ConnectionInit, ConnectionState};
use crate::channel::connection::{ConnectionContext, Effect};
use crate::channel::session::Session;
use crate::endpoint::RoleDetail;

#[derive(Clone)]
pub struct ConnectionActive {
    id: ConnectionId,
    session: Session,
    deprecation: Option<(Version, String)>,
    detail: RoleDetail,
}

impl ConnectionActive {
    #[must_use]
    pub fn id(&self) -> ConnectionId {
        self.id
    }

    #[must_use]
    pub fn version(&self) -> Version {
        self.session.protocol
    }

    /// The value the local role attached to this session, if it has type `T`.
    #[must_use]
    pub fn detail<T: 'static>(&self) -> Option<&T> {
        self.detail.downcast()
    }

    #[must_use]
    pub fn deprecation(&self) -> Option<(Version, &str)> {
        self.deprecation
            .as_ref()
            .map(|(version, note)| (*version, note.as_str()))
    }

    pub(in crate::channel::connection) fn session(&self) -> &Session {
        &self.session
    }

    pub(in crate::channel::connection) fn connect(
        id: ConnectionId,
        session: Session,
        deprecation: Option<(Version, String)>,
        detail: RoleDetail,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        let generation = context.begin_session();

        context.reset_checks();
        context.emit(Effect::Connection {
            connection: id,
            generation,
            session: session.clone(),
        });

        context.enter_session(
            Self {
                id,
                session,
                deprecation,
                detail,
            }
            .into(),
            generation,
        )
    }

    fn is_current(&self, connection: Option<ConnectionId>) -> bool {
        connection == Some(self.id)
    }

    pub(in crate::channel::connection) fn restart(
        self,
        reason: ErrorCode,
        notify_remote: bool,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        let attempt = context.end_session();

        context.emit(Effect::End {
            connection: Some(self.id),
            reason,
            notify_remote,
            final_close: false,
        });
        context.enter_attempt(ConnectionEnd { reason }.into(), attempt);

        let init = ConnectionInit { id: 0 };

        context.reset_checks();
        context.emit(Effect::Restart { attempt });
        context.emit(Effect::Release(self));

        init.into()
    }
}

impl From<ConnectionActive> for ConnectionState {
    fn from(active: ConnectionActive) -> Self {
        Self::Active(active)
    }
}

impl ConnectionHandler for ConnectionActive {
    fn current_session(&self) -> Result<Option<(ConnectionId, &Session)>, Error> {
        Ok(Some((self.id, &self.session)))
    }

    fn handle_control(
        self,
        control: Control,
        connection: Option<ConnectionId>,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        let current = self.is_current(connection);

        match control {
            Control::Pong if current => {
                context.record_activity();

                self.into()
            }
            Control::Ping if current => {
                context.record_activity();
                context.post(Control::Pong, connection);

                self.into()
            }
            Control::Close { reason } if current => context
                .continuation
                .end_session(self, reason, false, context),
            _ => self.into(),
        }
    }

    fn handle_check(self, context: &mut ConnectionContext) -> ConnectionState {
        let Some(health_check) = context.activity.health_check() else {
            return self.into();
        };

        if context.activity.take_activity() {
            return self.into();
        }

        if context.activity.increment_missed_checks() <= health_check.close_threshold {
            context.post(Control::Ping, Some(self.id));

            return self.into();
        }

        context
            .continuation
            .end_session(self, ErrorCode::Timeout, true, context)
    }

    fn close(
        self,
        reason: ErrorCode,
        notify_remote: bool,
        context: &mut ConnectionContext,
    ) -> ConnectionState {
        let end = context.close(Some(self.id), reason, notify_remote);

        // The last role detail or session codec can run user Drop code. Release after the lifecycle borrow.
        context.emit(Effect::Release(self));

        end
    }
}
