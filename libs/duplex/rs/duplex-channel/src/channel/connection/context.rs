use duplex_core::definition::ErrorCode;
use duplex_core::{ConnectionId, HealthCheck};
use duplex_transport::frame::Control;

use super::health::ActivityTracker;
use super::{ConnectionEnd, ConnectionState, Effect, Health};
use crate::endpoint::Continuation;

pub(in crate::channel::connection) struct ConnectionContext {
    pub(super) continuation: Continuation,
    pub(super) client_request_id: Option<u32>,
    pub(in crate::channel::connection) activity: ActivityTracker,

    next_epoch: u64,
    attempt: u64,
    generation: Option<u64>,
    effects: Vec<Effect>,
}

impl ConnectionContext {
    pub(in crate::channel::connection) fn new(
        continuation: Continuation,
        health_check: Option<HealthCheck>,
    ) -> Self {
        Self {
            continuation,
            client_request_id: None,
            activity: ActivityTracker::new(health_check),

            next_epoch: 1,
            attempt: 1,
            generation: None,
            effects: Vec::new(),
        }
    }

    pub(in crate::channel::connection) fn attempt(&self) -> u64 {
        self.attempt
    }

    pub(in crate::channel::connection) fn generation(&self) -> Option<u64> {
        self.generation
    }

    pub(in crate::channel::connection) fn advance_attempt(&mut self) -> u64 {
        self.next_epoch = self
            .next_epoch
            .checked_add(1)
            .expect("connection epoch exhausted");
        self.attempt = self.next_epoch;

        self.attempt
    }

    pub(in crate::channel::connection) fn begin_session(&mut self) -> u64 {
        let generation = self.advance_attempt();

        self.generation = Some(generation);

        generation
    }

    pub(in crate::channel::connection) fn end_session(&mut self) -> u64 {
        self.generation = None;
        self.client_request_id = None;

        self.advance_attempt()
    }

    pub(in crate::channel::connection) fn record_activity(&mut self) {
        self.activity.record_activity();
    }

    pub(in crate::channel::connection) fn reset_checks(&mut self) {
        self.activity.reset();
    }

    pub(in crate::channel::connection) fn drain(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub(in crate::channel::connection) fn post(
        &mut self,
        control: Control,
        connection: Option<ConnectionId>,
    ) {
        let generation = connection.and(self.generation);

        self.emit(Effect::Post {
            control,
            connection,
            attempt: None,
            generation,
        });
    }

    pub(in crate::channel::connection) fn emit(&mut self, effect: Effect) {
        self.effects.push(effect);
    }

    pub(in crate::channel::connection) fn close(
        &mut self,
        connection: Option<ConnectionId>,
        reason: ErrorCode,
        notify_remote: bool,
    ) -> ConnectionState {
        let attempt = self.end_session();

        self.emit(Effect::End {
            connection,
            reason,
            notify_remote,
            final_close: true,
        });
        self.emit(Effect::Close(reason));

        self.enter_attempt(ConnectionEnd { reason }.into(), attempt)
    }

    pub(in crate::channel::connection) fn enter_attempt(
        &mut self,
        state: ConnectionState,
        attempt: u64,
    ) -> ConnectionState {
        self.emit(Effect::Enter {
            state: state.clone(),
            generation: None,
            attempt: Some(attempt),
        });

        state
    }

    pub(in crate::channel::connection) fn enter_session(
        &mut self,
        state: ConnectionState,
        generation: u64,
    ) -> ConnectionState {
        self.emit(Effect::Enter {
            state: state.clone(),
            generation: Some(generation),
            attempt: None,
        });

        state
    }

    pub(in crate::channel::connection) fn resolve_health(&self, state: &ConnectionState) -> Health {
        self.activity
            .resolve_health(matches!(state, ConnectionState::Active(_)))
    }
}
