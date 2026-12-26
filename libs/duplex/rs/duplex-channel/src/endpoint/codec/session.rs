use duplex_core::{ErrorCode, MessageSegment};
use duplex_transport::Error;

/// Converts between the local message definitions and those the peer uses. A session
/// without one uses the native codec.
pub trait SessionCodec {
    fn encode_message(
        &self,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), Error>;

    fn encode_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<Vec<u8>, Error>;

    fn decode_message(
        &self,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode>;

    /// `type_id` is the local ID for a response and the peer's ID for a message.
    fn decode_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<Vec<u8>, Error>;
}
