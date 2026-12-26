use duplex_core::definition::ErrorCode;
use futures_channel::oneshot;

pub(super) enum State {
    Ready(ErrorCode),
    Receiver(oneshot::Receiver<ErrorCode>),
}
