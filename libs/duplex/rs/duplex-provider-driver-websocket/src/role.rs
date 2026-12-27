use duplex_core::ProviderSide;
use duplex_transport::RoleAttachment;
use duplex_transport_websocket::{WebSocketDriver, WebSocketFamily};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ProviderWebSocket;

impl RoleAttachment for ProviderWebSocket {
    type Side = ProviderSide;
    type TransportKind = WebSocketFamily;
}

pub type ProviderWebSocketDriver = WebSocketDriver<ProviderWebSocket>;
