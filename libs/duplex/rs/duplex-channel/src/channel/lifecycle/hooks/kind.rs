#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Hook {
    Open,
    Ack,
    Failure,
    Close,
    Health,
}
