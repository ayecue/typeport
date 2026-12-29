#![cfg(not(target_arch = "wasm32"))]

mod session;

mod driver;
mod server;

pub use driver::HttpDriver;
pub use duplex_transport_http::{
    ByteStream, DownstreamMode, EventStream, HTTP_STREAM_WINDOW, LongPoll, Mode, RECEIVED_HEADER,
    TRANSPORT_HEADER,
};
pub use server::{HttpOptions, HttpServer, ResponseBody};

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
