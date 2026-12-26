mod binding;
mod channel;
mod codec;
mod dispatch;
pub mod endpoint;
mod exchange;
#[cfg(all(feature = "handler", not(target_family = "wasm")))]
mod handler;
mod keys;
pub use binding::{
    Exchange, ExchangeCodec, InboundMessage, InboundNotification, OutboundMessage, ResponderOf,
    StreamExchange, StreamResponse, ValueResponse,
};
pub use channel::{
    Channel, ChannelOptions, CloseFuture, ConnectionActive, ConnectionEnd, ConnectionFailure,
    ConnectionInit, ConnectionState, DEFAULT_MAX_MESSAGE, HandlerAlreadyRegistered, Health, HookId,
    Limits, NextMessage, NextNotification, SendOptions, observation,
};
pub use dispatch::Dispatch;
pub use endpoint::{AttachError, WeakChannel};
pub use exchange::{
    IncomingStream, ItemWriter, PendingResponse, Responder, ResponseStream, StreamResponder,
    StreamWriter,
};
#[cfg(all(feature = "handler", not(target_family = "wasm")))]
pub use handler::{HandlerError, HandlerThread, ResponseWriter};
pub use observation::*;

pub const GENERATED_CODE_1_0: () = ();
