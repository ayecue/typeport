use duplex_core::{ClientSide, ProviderSide};
use duplex_transport::RoleAttachment;
use duplex_transport_websocket::WebSocketFamily;

#[derive(Debug, Default, Clone, Copy)]
pub struct TestClientRole;

impl RoleAttachment for TestClientRole {
    type Side = ClientSide;
    type TransportKind = WebSocketFamily;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct TestProviderRole;

impl RoleAttachment for TestProviderRole {
    type Side = ProviderSide;
    type TransportKind = WebSocketFamily;
}
