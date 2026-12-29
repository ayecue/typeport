use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::frame::Control;

use super::{ConnectionActive, ConnectionState, Health};
use crate::channel::session::Session;

pub(in crate::channel) type EffectContainer = Vec<Effect>;

pub(in crate::channel) enum Effect {
    Post {
        control: Control,
        connection: Option<ConnectionId>,
        attempt: Option<u64>,
        generation: Option<u64>,
    },
    Connection {
        connection: ConnectionId,
        generation: u64,
        session: Session,
    },
    Release(ConnectionActive),
    Restart {
        attempt: u64,
    },
    End {
        connection: Option<ConnectionId>,
        reason: ErrorCode,
        notify_remote: bool,
        final_close: bool,
    },
    Close(ErrorCode),
    Health {
        health: Health,
        generation: Option<u64>,
    },
    Enter {
        state: ConnectionState,
        generation: Option<u64>,
        attempt: Option<u64>,
    },
}
