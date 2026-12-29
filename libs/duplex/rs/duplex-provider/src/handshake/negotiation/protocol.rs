/// Generated only for provider bindings. The unit value is encoded using the selected codec.
pub trait ProviderProtocol: duplex_core::Protocol {
    const AUTOMATIC_ACK: Option<Self::Ack> = None;
}

/// Opts into a connect handler. A declared handshake may have a unit handshake value.
pub trait DeclaredHandshake: ProviderProtocol {}
