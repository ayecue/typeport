use duplex_client_driver_worker::ClientWorker;
use duplex_core::{ErrorCode, Role};
use duplex_provider_driver_worker::ProviderWorker;
use duplex_relay::Relay;
use duplex_transport::frame::CORE_MAJOR;
use duplex_transport::{ClientProviderPair, Driver, Transport, TransportOptions};
#[cfg(feature = "security")]
use duplex_transport::{Security, SecurityRole};
use duplex_transport_worker::{MessageTarget, PostMessageDriver, TransportSetup};
use wasm_bindgen::prelude::*;
use web_sys::MessagePort;

type MixedWorker = ClientProviderPair<ClientWorker, ProviderWorker>;
pub type PortTransport = Transport<PostMessageDriver<MixedWorker>>;

#[wasm_bindgen(module = "/tests/support/web/port.js")]
extern "C" {
    #[wasm_bindgen(extends = MessagePort, extends = MessageTarget)]
    #[derive(Clone)]
    pub type Port;

    #[wasm_bindgen(static_method_of = Port, js_name = reportFailure)]
    fn report_failure(message: &str);

    #[wasm_bindgen(static_method_of = Port, js_name = create)]
    fn create_port(replay: &str, data: &JsValue, failure: &str) -> Port;

    #[wasm_bindgen(method, getter)]
    pub fn peer(this: &Port) -> Port;

    #[wasm_bindgen(method, setter = duplicateReceipts)]
    pub fn set_duplicate_receipts(this: &Port, enabled: bool);

    #[wasm_bindgen(method, js_name = getSteps)]
    pub fn steps(this: &Port) -> String;

    #[wasm_bindgen(method, js_name = hasListeners)]
    pub fn has_listeners(this: &Port) -> bool;

    #[wasm_bindgen(method, getter = isClosed)]
    pub fn is_closed(this: &Port) -> bool;

    #[wasm_bindgen(method, setter = ackResponse)]
    pub fn set_ack_response(this: &Port, data: &JsValue);

    #[cfg(feature = "security")]
    #[wasm_bindgen(method, getter)]
    pub fn batch(this: &Port) -> JsValue;

    #[wasm_bindgen(method)]
    pub fn receive(this: &Port, data: &JsValue);
}

impl Port {
    pub const PING: &[u8] = &[CORE_MAJOR, 1, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0x88];

    pub fn create(replay: &str, data: &JsValue, failure: &str) -> Self {
        // wasm32-unknown-unknown has no stderr for the default panic hook.
        std::panic::set_hook(Box::new(|info| Self::report_failure(&info.to_string())));

        Self::create_port(replay, data, failure)
    }

    pub fn link_pair() -> (Self, Self) {
        let port = Self::create("linked", &JsValue::UNDEFINED, "");
        let peer = port.peer();

        (port, peer)
    }

    #[cfg(feature = "security")]
    pub fn authenticate(&self, role: SecurityRole) -> PortTransport {
        let (identity, peer) = match role {
            SecurityRole::Initiator => ([1; 32], [2; 32]),
            SecurityRole::Responder => ([2; 32], [1; 32]),
        };

        self.open_secure(
            Security::new(role)
                .with_identity(identity)
                .with_pinned_keys(vec![Security::derive_public_key(peer)])
                .with_batch_signatures(),
        )
    }

    #[cfg(feature = "security")]
    pub fn open_secure(&self, security: Security) -> PortTransport {
        self.open_with(TransportSetup::default().with_security(security))
    }

    pub fn open(&self) -> PortTransport {
        self.open_with(TransportOptions::default())
    }

    /// Returns the transport even if its start failed.
    fn open_with(&self, setup: impl Into<TransportSetup>) -> PortTransport {
        let prepared = setup.into().prepare(PostMessageDriver::new(
            self.clone().into(),
            ClientProviderPair::new(ClientWorker, ProviderWorker),
        ));
        let transport = prepared.transport().clone();
        let result = prepared.start();

        assert_eq!(result.err().map(|error| error.0), transport.end_reason());

        transport
    }

    pub fn spawn_relay<D: Driver>(
        transport: &Transport<D>,
        role: Role,
    ) -> (Relay<D>, duplex_local_messaging::Port) {
        Self::spawn_channel_relay(transport, 1, role)
    }

    pub fn spawn_channel_relay<D: Driver>(
        transport: &Transport<D>,
        channel: u32,
        role: Role,
    ) -> (Relay<D>, duplex_local_messaging::Port) {
        let mut peer = None;
        let relay = Relay::spawn_channel(transport, channel, role, |port| peer = Some(port));

        (relay, peer.unwrap())
    }

    #[cfg(feature = "worker")]
    pub fn encode_ping(channel: u8, sender: Role) -> Vec<u8> {
        let mut ping = Self::PING.to_vec();

        ping[3] = sender as u8;
        ping[4] = channel;

        ping
    }

    pub fn encode_disconnect(reason: ErrorCode) -> JsValue {
        js_sys::Array::of2(&"duplex:disconnected".into(), &(reason as u32).into()).into()
    }
}
