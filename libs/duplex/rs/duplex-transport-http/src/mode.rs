pub const HTTP_STREAM_WINDOW: u32 = 16 * 1024;

pub trait DownstreamMode: 'static {
    const TRANSPORT: &'static str;
    #[doc(hidden)]
    const MODE: Mode;
}

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    LongPoll,
    EventStream,
    ByteStream,
}

impl Mode {
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::LongPoll => "",
            Self::EventStream => "/events",
            Self::ByteStream => "/stream",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LongPoll;

#[derive(Debug, Clone, Copy)]
pub struct EventStream;

#[derive(Debug, Clone, Copy)]
pub struct ByteStream;

impl DownstreamMode for LongPoll {
    const MODE: Mode = Mode::LongPoll;
    const TRANSPORT: &'static str = "http";
}

impl DownstreamMode for EventStream {
    const MODE: Mode = Mode::EventStream;
    const TRANSPORT: &'static str = "sse";
}

impl DownstreamMode for ByteStream {
    const MODE: Mode = Mode::ByteStream;
    const TRANSPORT: &'static str = "http_stream";
}
