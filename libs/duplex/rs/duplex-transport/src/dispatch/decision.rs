#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchDecision {
    Proceed,
    Wait,
    Reject,
}
