use std::cell::RefCell;
use std::hash::{BuildHasher, RandomState};

use duplex_core::{Driver, Transport, WeakTransport};
use duplex_scheduler::{Clock, WebScheduler};
use typecast_stream::{BufferPool, OutboundRecord};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, MessagePort};

use super::target::MessageTarget;

const MESSAGE: &str = "message";

pub struct PostMessageDriver {
    target: MessageTarget,
    connection_id_rng: RefCell<fastrand::Rng>,
    listener: Closure<dyn FnMut(MessageEvent)>,
}

impl PostMessageDriver {
    #[must_use]
    pub fn create_transport(target: MessageTarget) -> Transport<Self> {
        Transport::new(|transport| Self::new(target, transport))
    }

    #[cfg(feature = "security")]
    #[must_use]
    pub fn create_secure_transport(
        target: MessageTarget,
        security: duplex_core::Security,
    ) -> Transport<Self> {
        Transport::with_security(|transport| Self::new(target, transport), security)
    }

    fn new(target: MessageTarget, transport: WeakTransport<Self>) -> Self {
        let listener = Self::create_listener(transport);
        let _ = target.add_event_listener_with_callback(MESSAGE, listener.as_ref().unchecked_ref());

        if let Some(port) = target.dyn_ref::<MessagePort>() {
            port.start();
        }

        let seed = RandomState::new().hash_one(WebScheduler.now());

        Self {
            target,
            connection_id_rng: RefCell::new(fastrand::Rng::with_seed(seed)),
            listener,
        }
    }

    fn create_listener(transport: WeakTransport<Self>) -> Closure<dyn FnMut(MessageEvent)> {
        let mut buffers = BufferPool::default();

        Closure::new(move |event: MessageEvent| {
            if let Some(payload) = Self::to_bytes(&event.data()) {
                let length = payload.length() as usize;

                transport.receive(buffers.create_record(length, |batch| payload.copy_to(batch)));
            }
        })
    }

    fn to_bytes(data: &JsValue) -> Option<js_sys::Uint8Array> {
        if data.is_instance_of::<js_sys::Uint8Array>() {
            Some(data.clone().unchecked_into())
        } else if data.is_instance_of::<js_sys::ArrayBuffer>() {
            Some(js_sys::Uint8Array::new(data))
        } else {
            None
        }
    }
}

impl Driver for PostMessageDriver {
    type Scheduler = WebScheduler;

    const CAPABILITIES: duplex_core::Capabilities = duplex_core::Capabilities::DUPLEX;

    fn transport_name(&self) -> &'static str {
        "worker"
    }

    fn send(&self, batch: OutboundRecord) {
        let batch = js_sys::Uint8Array::from(batch.as_slice());
        let transfer = js_sys::Array::of1(&batch.buffer());

        self.target.post_message_with_transfer(&batch, &transfer);
    }

    fn scheduler(&self) -> &WebScheduler {
        &WebScheduler
    }

    fn random_bytes(&self) -> [u8; 16] {
        let mut connection_id_rng = self.connection_id_rng.borrow_mut();

        std::array::from_fn(|_| connection_id_rng.u8(..))
    }
}

impl Drop for PostMessageDriver {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(MESSAGE, self.listener.as_ref().unchecked_ref());
    }
}
