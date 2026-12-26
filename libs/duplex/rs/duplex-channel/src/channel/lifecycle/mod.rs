pub(in crate::channel) mod close;
mod effects;
mod events;
pub(in crate::channel) mod hooks;
mod session;

pub use close::CloseFuture;
pub(in crate::channel) use effects::ConnectionEffectHandler;
pub(crate) use events::ChannelEmitter;
pub use hooks::HookId;
pub(in crate::channel) use session::SessionLifecycle;
