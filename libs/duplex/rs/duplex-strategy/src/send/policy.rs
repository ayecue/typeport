use super::{SendContext, SendDescription};

/// Resolves an ordered send without access to the payload, exchange or writer.
/// Before acceptance the bundle and local body limit apply. After negotiation
/// the channel supplies the saved bundle and resolves encoding, limits and urgency again.
/// `None` means the negotiated protocol cannot carry this message.
pub type BatchPolicy = fn(SendContext) -> Option<SendDescription>;
