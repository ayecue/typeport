pub trait ExchangeShape: 'static {
    const HAS_RESPONSE: bool;
    const HAS_MESSAGE_STREAM: bool;
    const HAS_RESPONSE_STREAM: bool;
}
