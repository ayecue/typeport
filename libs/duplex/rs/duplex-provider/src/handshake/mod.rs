mod acceptance;
mod codec;
mod decision;
mod negotiation;
mod refusal;

pub(crate) use acceptance::{Acceptance, Acknowledgment};
pub(crate) use codec::HandshakeCodec;
pub use codec::ProviderCodec;
pub(crate) use decision::HandshakeOutcome;
pub use decision::PendingConnection;
pub(crate) use negotiation::{Candidate, Negotiation};
pub use negotiation::{DeclaredHandshake, ProviderProtocol};
pub(crate) use refusal::EncodedRefusal;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
