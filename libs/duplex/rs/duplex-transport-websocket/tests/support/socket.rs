use std::time::Duration;

use duplex_transport_websocket::MessageLimits;
use tokio::io::DuplexStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{Data, OpCode};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Message};

pub const DEADLINE: Duration = Duration::from_secs(10);
pub const SMALL_PIPE_BYTES: usize = 1024;
pub const LARGE_PIPE_BYTES: usize = 64 * 1024;

pub struct SocketFixture;

impl SocketFixture {
    pub async fn create_pair(
        capacity: usize,
        limits: MessageLimits,
    ) -> (WebSocketStream<DuplexStream>, WebSocketStream<DuplexStream>) {
        Self::create_configured_pair(capacity, limits.create_websocket_config()).await
    }

    pub async fn create_configured_pair(
        capacity: usize,
        config: WebSocketConfig,
    ) -> (WebSocketStream<DuplexStream>, WebSocketStream<DuplexStream>) {
        let (near, far) = tokio::io::duplex(capacity);

        (
            WebSocketStream::from_raw_socket(near, Role::Server, Some(config)).await,
            WebSocketStream::from_raw_socket(far, Role::Client, None).await,
        )
    }

    pub fn create_fragment(bytes: &[u8], is_first: bool, is_last: bool) -> Message {
        let kind = if is_first {
            Data::Binary
        } else {
            Data::Continue
        };

        Message::Frame(Frame::message(
            Bytes::copy_from_slice(bytes),
            OpCode::Data(kind),
            is_last,
        ))
    }
}
