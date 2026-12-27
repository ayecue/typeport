#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Hook {
    Handshake,
    Ack,
    Failure,
    Close,
    Health,
}
