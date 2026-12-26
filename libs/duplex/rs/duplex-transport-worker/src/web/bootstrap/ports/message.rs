use wasm_bindgen::JsCast;
use web_sys::{MessageEvent, MessagePort};

use super::BootstrapPorts;
use crate::web::bootstrap::error::InvalidBootstrap;
use crate::web::message_port::OwnedPort;

pub(in crate::web::bootstrap) struct BootstrapMessage {
    event: MessageEvent,
    channels: Vec<u32>,
    ports: Vec<MessagePort>,
}

impl BootstrapMessage {
    /// Other messages on the global scope belong to the application.
    pub(in crate::web::bootstrap) fn read(event: MessageEvent) -> Option<Self> {
        let channels = event
            .data()
            .dyn_into::<js_sys::Uint32Array>()
            .ok()?
            .to_vec();
        let ports = event
            .ports()
            .iter()
            .map(JsCast::dyn_into)
            .collect::<Result<Vec<MessagePort>, _>>()
            .ok()?;

        if ports.is_empty() {
            return None;
        }

        Some(Self {
            event,
            channels,
            ports,
        })
    }

    /// Takes ownership of the ports. No other bootstrap listener sees the message.
    pub(in crate::web::bootstrap) fn claim(
        self,
    ) -> Option<Result<BootstrapPorts, InvalidBootstrap>> {
        self.event.stop_immediate_propagation();

        let mut transferred = self.ports.into_iter();
        let main = OwnedPort::new(transferred.next()?);
        let mut ports = Vec::<OwnedPort>::with_capacity(transferred.len());
        let mut duplicate = false;

        // A custom message target can repeat a port. Close each distinct port once on failure.
        for port in transferred {
            if main.port() == &port || ports.iter().any(|other| other.port() == &port) {
                duplicate = true;
            } else {
                ports.push(OwnedPort::new(port));
            }
        }

        if duplicate {
            return Some(Err(InvalidBootstrap::DuplicatePort));
        }

        Some(BootstrapPorts::new(main, &self.channels, ports))
    }
}
