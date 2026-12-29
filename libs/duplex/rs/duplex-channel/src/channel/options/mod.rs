mod limits;
mod send;
mod settings;
mod validation;

pub use limits::Limits;
pub use send::SendOptions;
pub(crate) use settings::ChannelSettings;
pub use settings::{ChannelOptions, DEFAULT_MAX_MESSAGE};
pub use validation::ValidationSettings;
