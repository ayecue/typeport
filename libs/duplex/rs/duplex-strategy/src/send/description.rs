use crate::Bundle;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Urgency {
    Ordinary,
    Prompt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Encoding {
    /// Queue the local body. Resolve the description again after negotiation.
    Pending,
    /// Use the negotiated minor of a session without a conversion codec.
    Native,
    /// Map both the message ID and body through the session codec.
    Convert,
}

/// A selection for one typed value. It neither reserves capacity nor transfers ownership.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SendDescription {
    /// Only the negotiated codec may translate this local ID to the peer's ID.
    pub message: u32,
    pub encoding: Encoding,
    pub urgency: Urgency,
    pub bundle: Bundle,
    /// Maximum encoded frame size, including its header. May tighten the channel limit.
    pub frame_limit: usize,
    /// Maximum encoded body size. Cannot relax a mandatory declared limit.
    pub body_limit: usize,
}
