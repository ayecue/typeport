use std::cell::{Cell, RefCell};

use duplex_core::definition::{ErrorCode, Version};
use duplex_core::{ConnectionId, HealthCheck};
use duplex_transport::{Driver, TimerOf};

use super::active::ActiveSession;
use crate::channel::connection::{Connection, ConnectionState, Health};
use crate::endpoint::Continuation;

pub(in crate::channel) struct SessionLifecycle<D: Driver> {
    pub(in crate::channel) monitor: Option<crate::channel::observation::ChannelMonitor>,
    pub(super) connection: RefCell<Connection>,
    pub(super) active: Cell<Option<ActiveSession>>,
    last_end: Cell<Option<(u64, ErrorCode)>>,
    pub(super) health_checks: RefCell<Option<TimerOf<D>>>,

    pub(super) health_check: Option<HealthCheck>,
}

impl<D: Driver> SessionLifecycle<D> {
    pub(in crate::channel) fn new(
        id: u32,
        continuation: Continuation,
        health_check: Option<HealthCheck>,
        monitor: Option<crate::channel::observation::ChannelMonitor>,
    ) -> Self {
        Self {
            monitor,
            connection: RefCell::new(Connection::new(id, continuation, health_check)),
            active: Cell::new(None),
            last_end: Cell::new(None),
            health_checks: RefCell::new(None),
            health_check,
        }
    }

    pub(in crate::channel) fn initial_threshold(&self) -> Option<usize> {
        self.health_check.map(|check| check.close_threshold)
    }

    pub(in crate::channel) fn state(&self) -> ConnectionState {
        self.connection.borrow().state().clone()
    }

    pub(in crate::channel) fn current_connection(&self) -> Option<ConnectionId> {
        self.active.get().map(|active| active.connection)
    }

    pub(in crate::channel) fn current_generation(&self) -> Option<u64> {
        self.active.get().map(|active| active.generation)
    }

    pub(in crate::channel) fn has_active(&self) -> bool {
        self.active.get().is_some()
    }

    pub(in crate::channel) fn is_current(&self, connection: ConnectionId) -> bool {
        self.active
            .get()
            .is_some_and(|active| active.connection == connection)
    }

    pub(in crate::channel) fn is_generation(&self, generation: u64) -> bool {
        self.active
            .get()
            .is_some_and(|active| active.generation == generation)
    }

    pub(in crate::channel) fn attempt(&self) -> u64 {
        self.connection.borrow().attempt()
    }

    pub(in crate::channel) fn is_attempt(&self, attempt: u64) -> bool {
        self.attempt() == attempt
    }

    /// The ID of the `Open` whose decision is pending.
    pub(in crate::channel) fn client_request_id(&self) -> Option<u32> {
        self.connection.borrow().client_request_id()
    }

    pub(in crate::channel) fn claim(&self, id: u32) -> u64 {
        let epoch = self.connection.borrow_mut().claim(id);

        if let Some(monitor) = &self.monitor {
            monitor.set_phase(duplex_transport::HandshakeState::Validating);
        }

        epoch
    }

    pub(in crate::channel) fn reject(&self) {
        self.connection.borrow_mut().reject();
    }

    pub(in crate::channel) fn record_end_reason(&self, reason: ErrorCode) {
        self.last_end.set(Some((self.attempt(), reason)));
    }

    pub(in crate::channel) fn last_end_reason(&self) -> Option<ErrorCode> {
        self.last_end.get().map(|(_, reason)| reason)
    }

    pub(in crate::channel) fn last_retirement(&self) -> Option<u64> {
        self.last_end.get().map(|(attempt, _)| attempt)
    }

    pub(in crate::channel) fn control_minor(&self) -> Option<u16> {
        self.connection
            .borrow()
            .session()
            .map(|session| session.core.minor)
    }

    pub(in crate::channel) fn version(&self) -> Option<Version> {
        self.connection
            .borrow()
            .session()
            .map(|session| session.protocol)
    }

    pub(in crate::channel) fn health(&self) -> Health {
        self.connection.borrow().health()
    }

    pub(in crate::channel) fn close_reason(&self) -> Option<ErrorCode> {
        self.connection.borrow().reason()
    }

    pub(in crate::channel) fn did_handshake_fail(&self) -> bool {
        matches!(
            self.connection.borrow().state(),
            ConnectionState::Failure(_)
        )
    }
}
