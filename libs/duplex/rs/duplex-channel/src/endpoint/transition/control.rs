use duplex_core::{ConnectionId, ErrorCode, Version};

/// The channel supplies the ID of the attempt.
pub struct OpenControl<'a> {
    pub protocol: Version,
    pub fingerprint: u32,
    pub payload: &'a [u8],
}

/// The channel supplies the ID of the `Open` it responds to.
pub struct RefuseControl {
    pub reason: ErrorCode,
    pub protocol: Version,
    pub majors: Vec<u16>,
    pub payload: Vec<u8>,
}

/// The channel supplies the ID of the `Open` it responds to.
#[derive(Clone)]
pub struct AckControl {
    pub connection: ConnectionId,
    pub core: Version,
    pub protocol: Version,
    pub fingerprint: u32,
    pub deprecation: Option<String>,
    pub payload: Vec<u8>,
}
