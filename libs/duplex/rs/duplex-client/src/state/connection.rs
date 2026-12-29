use duplex_channel::{ConnectionEnd, ConnectionInit, ConnectionState};
use duplex_core::{ErrorCode, Protocol};

use super::ClientActive;
use crate::ClientFailure;

pub enum ClientState<Pr: Protocol> {
    Init(ConnectionInit),
    Active(ClientActive<Pr>),
    Failure(ClientFailure<Pr>),
    End(ConnectionEnd),
}

impl<Pr: Protocol> Clone for ClientState<Pr> {
    fn clone(&self) -> Self {
        match self {
            Self::Init(init) => Self::Init(*init),
            Self::Active(active) => Self::Active(active.clone()),
            Self::Failure(failure) => Self::Failure(failure.clone()),
            Self::End(end) => Self::End(*end),
        }
    }
}

impl<Pr: Protocol> ClientState<Pr> {
    #[must_use]
    pub fn reason(&self) -> Option<ErrorCode> {
        match self {
            Self::Init(_) | Self::Active(_) => None,
            Self::Failure(failure) => Some(failure.reason()),
            Self::End(end) => Some(end.reason()),
        }
    }
}

impl<Pr: Protocol> From<ConnectionState> for ClientState<Pr> {
    fn from(state: ConnectionState) -> Self {
        match state {
            ConnectionState::Init(init) => Self::Init(init),
            ConnectionState::Active(active) => Self::Active(ClientActive::new(active)),
            ConnectionState::Failure(failure) => Self::Failure(ClientFailure::new(failure)),
            ConnectionState::End(end) => Self::End(end),
        }
    }
}
