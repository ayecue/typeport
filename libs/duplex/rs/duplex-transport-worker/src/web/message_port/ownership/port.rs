use duplex_core::ErrorCode;
use wasm_bindgen::JsCast;
use web_sys::MessagePort;

use crate::MessageTarget;
use crate::web::message_port::control::PortControl;

/// Closes the port when dropped. Without a transport, dropping it also disconnects the peer.
pub(in crate::web) struct OwnedPort {
    port: MessagePort,
    has_transport: bool,
}

impl OwnedPort {
    pub(in crate::web) fn new(port: MessagePort) -> Self {
        Self {
            port,
            has_transport: false,
        }
    }

    pub(in crate::web) fn port(&self) -> &MessagePort {
        &self.port
    }

    pub(super) fn bind(&mut self) -> MessageTarget {
        self.has_transport = true;

        self.port.clone().unchecked_into()
    }
}

impl Drop for OwnedPort {
    fn drop(&mut self) {
        if !self.has_transport {
            // Not every browser reports a closed port to its peer.
            let _ = self
                .port
                .post_message(&PortControl::Disconnected(ErrorCode::ConnectionLoss).encode());
        }

        self.port.close();
    }
}
