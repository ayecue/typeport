//! Configures provider routers, handshake decisions and adjacent major conversions
//! before publishing a listener to its transport.
mod channel;
mod error;
mod handshake;
mod listener;
mod migration;
mod sender;
mod setup;

pub use channel::ProviderChannel;
pub use error::ListenError;
pub use handshake::{DeclaredHandshake, PendingConnection, ProviderCodec, ProviderProtocol};
pub use migration::{Migration, MigrationFailure};
pub use sender::ProviderSender;
pub use setup::Provider;

/// Minimum runtime contract required by generated provider modules.
pub const GENERATED_CODE_1_0: () = ();
