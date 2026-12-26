use duplex_core::ClientSide;
use duplex_transport::RoleAttachment;
use duplex_transport_websocket::{WebSocketDriver, WebSocketFamily};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ClientWebSocket;

impl RoleAttachment for ClientWebSocket {
    type Family = WebSocketFamily;
    type Side = ClientSide;
}

pub type ClientWebSocketDriver = WebSocketDriver<ClientWebSocket>;
