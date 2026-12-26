use crate::security::handshake::{Handshake, HandshakeOutcome};

pub(super) enum State {
    Handshake(Box<Handshake>),
    Ready(Box<HandshakeOutcome>),
    Failure,
}
