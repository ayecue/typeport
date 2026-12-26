use duplex_core::ConnectionId;
use duplex_core::definition::{ErrorCode, Version};
use duplex_transport::Driver;
use duplex_transport::frame::Control;

use super::SessionLifecycle;
use super::active::ActiveSession;
use crate::channel::connection::EffectContainer;
use crate::channel::session::Session;
use crate::endpoint::RoleDetail;

impl<D: Driver> SessionLifecycle<D> {
    pub(crate) fn handle_control(
        &self,
        control: Control,
        connection: Option<ConnectionId>,
    ) -> EffectContainer {
        let effects = self
            .connection
            .borrow_mut()
            .handle_control(control, connection);

        self.refresh_active();

        effects
    }

    pub(in crate::channel) fn check(&self) -> EffectContainer {
        let effects = self.connection.borrow_mut().check();

        self.refresh_active();

        effects
    }

    pub(in crate::channel) fn record_activity(&self) -> EffectContainer {
        let effects = self.connection.borrow_mut().record_activity();

        if !effects.is_empty() {
            self.refresh_active();
        }

        effects
    }

    pub(in crate::channel) fn activate(
        &self,
        connection: ConnectionId,
        session: Session,
        deprecation: Option<(Version, String)>,
        detail: RoleDetail,
    ) -> EffectContainer {
        let effects =
            self.connection
                .borrow_mut()
                .activate(connection, session, deprecation, detail);

        self.refresh_active();
        // A provider can receive a synchronous reply before the effects run.
        if let Some(monitor) = &self.monitor
            && let Some(active) = self.active.get()
        {
            monitor.activate(active.core, active.protocol);
        }

        effects
    }

    pub(in crate::channel) fn fail_open(
        &self,
        reason: ErrorCode,
        connection: Option<ConnectionId>,
        detail: RoleDetail,
    ) -> EffectContainer {
        self.connection
            .borrow_mut()
            .fail_open(reason, connection, detail)
    }

    pub(in crate::channel) fn close(
        &self,
        reason: ErrorCode,
        notify_remote: bool,
    ) -> EffectContainer {
        let effects = self.connection.borrow_mut().close(reason, notify_remote);

        self.refresh_active();

        effects
    }

    fn refresh_active(&self) {
        let state = self.connection.borrow();
        let active = state
            .current_id()
            .zip(state.generation())
            .zip(state.session())
            .map(|((connection, generation), session)| ActiveSession {
                connection,
                generation,
                core: session.core,
                protocol: session.protocol,
                has_codec: session.has_codec(),
            });

        self.active.set(active);
    }
}
