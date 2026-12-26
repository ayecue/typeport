mod context;
mod continuation;
mod effect;
mod health;
mod machine;
mod state;

use context::ConnectionContext;
pub(in crate::channel) use effect::{Effect, EffectContainer};
pub use health::Health;
pub(in crate::channel) use machine::Connection;
pub use state::{
    ConnectionActive, ConnectionEnd, ConnectionFailure, ConnectionInit, ConnectionState,
};
