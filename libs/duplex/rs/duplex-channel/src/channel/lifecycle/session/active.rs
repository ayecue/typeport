use duplex_core::ConnectionId;
use duplex_core::definition::Version;
use duplex_transport::{Driver, Error};

use super::SessionLifecycle;
use crate::channel::session::Session;

#[derive(Clone, Copy)]
pub(in crate::channel) struct ActiveSession {
    pub(super) connection: ConnectionId,
    pub(super) generation: u64,
    pub(super) core: Version,
    pub(super) protocol: Version,
    pub(super) has_codec: bool,
}

impl ActiveSession {
    pub(super) fn session(self) -> Session {
        Session {
            core: self.core,
            protocol: self.protocol,
            codec: None,
        }
    }
}

impl<D: Driver> SessionLifecycle<D> {
    pub(in crate::channel) fn find_session(&self, connection: ConnectionId) -> Option<Session> {
        let active = self
            .active
            .get()
            .filter(|active| active.connection == connection)?;

        if !active.has_codec {
            return Some(active.session());
        }

        self.connection.borrow().session().cloned()
    }

    pub(in crate::channel) fn find_session_with_generation(
        &self,
        connection: ConnectionId,
    ) -> Option<(u64, Session)> {
        let active = self
            .active
            .get()
            .filter(|active| active.connection == connection)?;

        if !active.has_codec {
            return Some((active.generation, active.session()));
        }

        self.connection
            .borrow()
            .session()
            .cloned()
            .map(|session| (active.generation, session))
    }

    pub(in crate::channel) fn active_session(
        &self,
    ) -> Result<Option<(ConnectionId, Session)>, Error> {
        self.active_route()
            .map(|route| route.map(|(connection, _, session)| (connection, session)))
    }

    pub(in crate::channel) fn active_route(
        &self,
    ) -> Result<Option<(ConnectionId, u64, Session)>, Error> {
        match self.active.get() {
            Some(active) if !active.has_codec => Ok(Some((
                active.connection,
                active.generation,
                active.session(),
            ))),
            _ => self.connection.borrow().current_session(),
        }
    }
}
