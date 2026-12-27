use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) enum TimeoutState {
    At(Duration),
    CreditWait { budget: Duration },
}
