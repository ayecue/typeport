use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use duplex_transport::frame::Control;

use super::{
    ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionHandler, ConnectionInit,
};
use crate::channel::connection::ConnectionContext;
use crate::channel::session::Session;

#[derive(Clone)]
pub enum ConnectionState {
    Init(ConnectionInit),
    Active(ConnectionActive),
    Failure(ConnectionFailure),
    End(ConnectionEnd),
}

macro_rules! each_state {
    ($state:expr, |$handler:ident| $call:expr) => {
        match $state {
            ConnectionState::Init($handler) => $call,
            ConnectionState::Active($handler) => $call,
            ConnectionState::Failure($handler) => $call,
            ConnectionState::End($handler) => $call,
        }
    };
}

impl ConnectionState {
    #[must_use]
    pub fn reason(&self) -> Option<ErrorCode> {
        each_state!(self, |state| ConnectionHandler::reason(state))
    }

    pub(in crate::channel::connection) fn current_session(
        &self,
    ) -> Result<Option<(ConnectionId, &Session)>, Error> {
        each_state!(self, |state| ConnectionHandler::current_session(state))
    }

    pub(in crate::channel::connection) fn handle_control(
        self,
        control: Control,
        connection: Option<ConnectionId>,
        context: &mut ConnectionContext,
    ) -> Self {
        each_state!(self, |state| state
            .handle_control(control, connection, context))
    }

    pub(in crate::channel::connection) fn handle_check(
        self,
        context: &mut ConnectionContext,
    ) -> Self {
        each_state!(self, |state| state.handle_check(context))
    }

    pub(in crate::channel::connection) fn close(
        self,
        reason: ErrorCode,
        notify_remote: bool,
        context: &mut ConnectionContext,
    ) -> Self {
        each_state!(self, |state| state.close(reason, notify_remote, context))
    }
}
