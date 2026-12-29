use super::ExchangeShape;

pub struct NoResponse;

impl ExchangeShape for NoResponse {
    const HAS_MESSAGE_STREAM: bool = false;
    const HAS_RESPONSE: bool = false;
    const HAS_RESPONSE_STREAM: bool = false;
}
