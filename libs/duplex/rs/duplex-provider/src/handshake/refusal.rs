use duplex_channel::endpoint::RefuseControl;
use duplex_core::{ErrorCode, Protocol};

/// The reason and encoded payload of a `Refuse`.
pub(crate) struct EncodedRefusal {
    reason: ErrorCode,
    payload: Vec<u8>,
}

impl EncodedRefusal {
    pub(crate) fn new(reason: ErrorCode) -> Self {
        Self {
            reason,
            payload: Vec::new(),
        }
    }

    pub(crate) fn from_denial(payload: Vec<u8>) -> Self {
        Self {
            reason: ErrorCode::Denial,
            payload,
        }
    }

    pub(crate) fn is_denial(&self) -> bool {
        self.reason == ErrorCode::Denial
    }

    pub(crate) fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub(crate) fn with_payload(mut self, payload: Vec<u8>) -> Self {
        self.payload = payload;

        self
    }

    pub(crate) fn into_control<Pr: Protocol>(self, majors: Vec<u16>) -> RefuseControl {
        RefuseControl {
            reason: self.reason,
            protocol: Pr::VERSION,
            majors,
            payload: self.payload,
        }
    }
}
