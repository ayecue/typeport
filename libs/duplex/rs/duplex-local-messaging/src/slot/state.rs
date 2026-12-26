use std::task::Waker;

#[derive(Default)]
pub(super) struct SlotState {
    pub(super) batch: Option<Vec<u8>>,
    pub(super) awaiting_ack: bool,
    pub(super) close_batch: Option<Vec<u8>>,
    pub(super) is_closed: bool,
    pub(super) is_sealed: bool,
    pub(super) sender_waker: Option<Waker>,
    pub(super) receiver_waker: Option<Waker>,
}
