use crate::ErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCategory {
    Read,
    Write,
    Flush,
    Framing,
    Security,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransportEnd {
    pub reason: ErrorCode,
    pub failure: Option<FailureCategory>,
}
