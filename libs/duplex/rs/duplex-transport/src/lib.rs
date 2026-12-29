pub(crate) use duplex_core::{ErrorCode, Role, Version, definition};

pub mod codec;
mod dispatch;
mod driver;
/// Integration contract for channels and relays.
pub mod endpoint;
mod error;
pub mod frame;
mod handle;
mod hub;
mod input;
mod keys;
mod lifecycle;
pub mod monitoring;
mod output;
#[cfg(feature = "security")]
mod security;
mod state;
mod weak;

pub use driver::{
    ClientProviderPair, CompletionMode, DEFAULT_STREAM_WINDOW, Driver, DriverCapabilities,
    PreparedTransport, RecordCapacity, RoleAttachment, StartError, Submission, TimerOf,
};
#[cfg(feature = "scheduler")]
pub use duplex_scheduler::Scheduler;
pub use duplex_strategy::{Bundle, DeliveryStatus, OrderedQueues, OrderedStrategy, OutboxGrant};
pub use error::{DecodeFailure, EncodeFailure, Error};
pub use handle::Transport;
pub use hub::Hub;
pub use monitoring::*;
pub use output::OrderedStrategyFactory;
#[cfg(feature = "security")]
pub use security::{EntropyUnavailable, Security, SecurityRole};
pub use weak::WeakTransport;

pub const GENERATED_CODE_1_0: () = ();
