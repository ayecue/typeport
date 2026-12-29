use duplex_core::{ErrorCode, MessageSegment};
use duplex_transport::Error;

/// Outcome of an inbound legacy message interception on a migrated session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterceptOutcome {
    /// Not intercepted; proceed with normal decoding and provider routing.
    Pass,
    /// Handled directly without replying (for example, a legacy notification).
    Handled,
    /// Reply directly with an older-format `ResponseEnd` payload.
    RespondEnd(Vec<u8>),
    /// Reply directly with an older-format `Failure` payload.
    RespondFailure(Vec<u8>),
    /// Reply directly with older-format stream frames (`start`, `items`, `end`).
    RespondStream {
        start: Option<Vec<u8>>,
        items: Vec<Vec<u8>>,
        end: Option<Vec<u8>>,
    },
    /// Reject the legacy request with a protocol error code.
    Reject(ErrorCode),
}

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

    /// Optional hook to intercept an inbound legacy message before decoding it for the native peer.
    fn intercept_message(&self, _type_id: u32, _body: &[u8], _minor: u16) -> InterceptOutcome {
        InterceptOutcome::Pass
    }
}
