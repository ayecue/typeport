mod connection;
mod driver;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod options;
#[cfg(target_arch = "wasm32")]
mod web;

pub use driver::HttpDriver;
pub use duplex_transport_http::{
    ByteStream, DownstreamMode, EventStream, HTTP_STREAM_WINDOW, LongPoll, Mode, RECEIVED_HEADER,
    TRANSPORT_HEADER,
};
#[cfg(not(target_arch = "wasm32"))]
use native as platform;
pub use options::{HttpOptions, OptionsError};
#[cfg(target_arch = "wasm32")]
use web as platform;
