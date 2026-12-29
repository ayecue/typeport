//! Typed outgoing messages and scoped delivery for provider extensions.
mod catalog;
mod delivery;
mod sender;
mod session;

pub use catalog::Catalog;
pub use delivery::Delivery;
pub use duplex_core::{Message, Peer, ProviderSide, SnapshotMessage};
pub use sender::Sender;
pub use session::Session;

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
