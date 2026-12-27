use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, HealthCheck};
use duplex_transport::Error;
use duplex_transport::frame::Control;

use super::{
    ConnectionActive, ConnectionContext, ConnectionEnd, ConnectionInit, ConnectionState, Effect,
    EffectContainer, Health,
};
use crate::channel::session::Session;
use crate::endpoint::{Continuation, RoleDetail};

pub(in crate::channel) struct Connection {
    state: ConnectionState,
    context: ConnectionContext,
}

impl Connection {
    pub(in crate::channel) fn new(
        id: u32,
        continuation: Continuation,
        health_check: Option<HealthCheck>,
    ) -> Self {
        Self {
            state: ConnectionInit { id }.into(),
            context: ConnectionContext::new(continuation, health_check),
        }
    }

    pub(in crate::channel) fn state(&self) -> &ConnectionState {
        &self.state
    }

    pub(in crate::channel) fn attempt(&self) -> u64 {
        self.context.attempt()
    }

    pub(in crate::channel) fn generation(&self) -> Option<u64> {
        self.context.generation()
    }

    pub(in crate::channel) fn client_request_id(&self) -> Option<u32> {
        self.context.client_request_id
    }

    pub(in crate::channel) fn claim(&mut self, id: u32) -> u64 {
        self.context.client_request_id = Some(id);

        self.context.advance_attempt()
    }

    pub(in crate::channel) fn reject(&mut self) {
        self.context.client_request_id = None;
        self.context.advance_attempt();
    }

    pub(in crate::channel) fn activate(
        &mut self,
        connection: ConnectionId,
        session: Session,
        deprecation: Option<(duplex_core::Version, String)>,
        detail: RoleDetail,
    ) -> EffectContainer {
        self.context.client_request_id = None;

        self.transition(|_, context| {
            ConnectionActive::connect(connection, session, deprecation, detail, context)
        })
    }

    pub(in crate::channel) fn fail_open(
        &mut self,
        reason: ErrorCode,
        connection: Option<ConnectionId>,
        detail: RoleDetail,
    ) -> EffectContainer {
        self.transition(|_, context| ConnectionInit::fail(reason, connection, detail, context))
    }

    pub(in crate::channel) fn handle_control(
        &mut self,
        control: Control,
        connection: Option<ConnectionId>,
    ) -> EffectContainer {
        self.transition(|state, context| state.handle_control(control, connection, context))
    }

    pub(in crate::channel) fn check(&mut self) -> EffectContainer {
        self.transition(ConnectionState::handle_check)
    }

    pub(in crate::channel) fn close(
        &mut self,
        reason: ErrorCode,
        notify_remote: bool,
    ) -> EffectContainer {
        self.transition(|state, context| state.close(reason, notify_remote, context))
    }

    pub(in crate::channel) fn record_activity(&mut self) -> EffectContainer {
        if !self.context.activity.has_missed_checks() {
            self.context.activity.mark_activity();

            return Vec::new();
        }

        let previous_health = self.context.resolve_health(&self.state);

        self.context.record_activity();
        self.emit_health_change(previous_health);

        self.drain()
    }

    pub(in crate::channel) fn current_session(
        &self,
    ) -> Result<Option<(ConnectionId, u64, Session)>, Error> {
        self.state.current_session().map(|route| {
            route.and_then(|(connection, session)| {
                self.context
                    .generation()
                    .map(|generation| (connection, generation, session.clone()))
            })
        })
    }

    pub(in crate::channel) fn current_id(&self) -> Option<ConnectionId> {
        match &self.state {
            ConnectionState::Active(active) => Some(active.id()),
            _ => None,
        }
    }

    pub(in crate::channel) fn session(&self) -> Option<&Session> {
        match &self.state {
            ConnectionState::Active(active) => Some(active.session()),
            _ => None,
        }
    }

    pub(in crate::channel) fn reason(&self) -> Option<ErrorCode> {
        self.state.reason()
    }

    pub(in crate::channel) fn health(&self) -> Health {
        self.context.resolve_health(&self.state)
    }

    fn transition(
        &mut self,
        transition: impl FnOnce(ConnectionState, &mut ConnectionContext) -> ConnectionState,
    ) -> EffectContainer {
        let previous_health = self.health();
        let state = std::mem::replace(
            &mut self.state,
            ConnectionEnd {
                reason: ErrorCode::ClosedChannel,
            }
            .into(),
        );

        self.state = transition(state, &mut self.context);
        self.emit_health_change(previous_health);

        self.drain()
    }

    fn emit_health_change(&mut self, previous_health: Health) {
        let health = self.health();

        if health != previous_health && self.current_id().is_some() {
            self.context.emit(Effect::Health {
                health,
                generation: self.context.generation(),
            });
        }
    }

    fn drain(&mut self) -> EffectContainer {
        self.context.drain()
    }
}
