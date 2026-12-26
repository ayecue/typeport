use http::header::{HeaderMap, HeaderValue};

use super::TransportId;

pub const BATCHES: &str = "application/octet-stream";
pub const EVENT_STREAM: &str = "text/event-stream";

pub const TRANSPORT_HEADER: &str = "duplex-transport";
pub const RECEIVED_HEADER: &str = "duplex-received";

#[derive(Debug, Clone, Copy)]
pub enum TransportClaim {
    Nothing,
    Transport(TransportId),
    Invalid,
}

#[derive(Debug, Clone, Copy)]
pub struct RequestHeaders {
    pub transport: TransportClaim,
    pub last_batch: u64,
    pub has_acknowledgement: bool,
}

impl RequestHeaders {
    pub fn parse(headers: &HeaderMap) -> Self {
        let transport = match headers.get(TRANSPORT_HEADER) {
            None => TransportClaim::Nothing,
            Some(_) if headers.get_all(TRANSPORT_HEADER).iter().count() > 1 => {
                TransportClaim::Invalid
            }
            Some(id) => TransportId::parse(id.as_bytes())
                .map_or(TransportClaim::Invalid, TransportClaim::Transport),
        };
        let mut values = headers.get_all(RECEIVED_HEADER).iter();
        let last_batch = values
            .next()
            .and_then(Self::parse_number)
            .filter(|_| values.next().is_none());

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
