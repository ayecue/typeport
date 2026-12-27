use std::time::Duration;

use duplex_core::ConnectionId;

use super::TimeoutState;
use crate::codec::Body;

pub(crate) enum InboundState {
    Ready {
        connection: ConnectionId,
        body: Body,
        deadline: Option<Duration>,
    },
    HandlerActive {
        connection: ConnectionId,
        timeout: Option<TimeoutState>,
    },
    // The exchange ID stays reserved until the rejection is written or deferred.
    Rejection,
    Complete,
}
