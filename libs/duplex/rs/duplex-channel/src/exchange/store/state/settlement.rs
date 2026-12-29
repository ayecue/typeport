use std::task::Waker;

use duplex_transport::Error;

use crate::exchange::Event;

pub(crate) struct PendingSettlement {
    pub(crate) event: Event,
    pub(crate) stream_error: Error,
    pub(crate) waker: Option<Waker>,
    pub(crate) cancellation: bool,
    pub(crate) outcome: Option<Event>,
}
