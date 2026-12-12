use hyper::header::{HeaderMap, HeaderValue};

use super::TransportId;

pub const TRANSPORT_HEADER: &str = "duplex-transport";
pub const RECEIVED_HEADER: &str = "duplex-received";

#[derive(Debug, Clone, Copy)]
pub(crate) enum TransportClaim {
    Nothing,
    Transport(TransportId),
    Invalid,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ClientRequest {
    pub(crate) transport: TransportClaim,
    pub(crate) last_batch: u64,
    pub(crate) has_acknowledgement: bool,
}

impl ClientRequest {
    pub(crate) fn parse(headers: &HeaderMap) -> Self {
        let transport = match headers.get(TRANSPORT_HEADER) {
            None => TransportClaim::Nothing,
            Some(id) => TransportId::parse(id.as_bytes())
                .map_or(TransportClaim::Invalid, TransportClaim::Transport),
        };
        let last_batch = headers.get(RECEIVED_HEADER).and_then(Self::parse_number);

        Self {
            transport,
            last_batch: last_batch.unwrap_or(0),
            has_acknowledgement: last_batch.is_some(),
        }
    }

    fn parse_number(value: &HeaderValue) -> Option<u64> {
        value.to_str().ok()?.trim().parse().ok()
    }
}
