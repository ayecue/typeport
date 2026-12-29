//! Opens a Duplex client on an existing transport. Generated client modules supply
//! peer descriptors and routers; all traffic uses the shared `duplex_channel::Channel`.
mod channel;
mod error;
mod failure;
mod handshake;
mod sender;
mod setup;
mod state;

pub use channel::ClientChannel;
pub use error::ConnectError;
pub use failure::{VersionConflict, VersionRefusal, VersionSubject};
pub use handshake::ClientCodec;
pub use sender::ClientSender;
pub use setup::Client;
pub use state::{ClientActive, ClientFailure, ClientState};

/// Minimum runtime contract required by generated client modules.
pub const GENERATED_CODE_1_0: () = ();
