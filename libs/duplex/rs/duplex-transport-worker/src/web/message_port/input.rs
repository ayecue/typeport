use std::cell::RefCell;

use duplex_transport::{DriverCapabilities, WeakTransport};
use typecast_stream::BufferPool;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::MessageEvent;

use super::control::PortControl;
use super::driver::PostMessageDriver;
use crate::{MessageTarget, WorkerFamily};

const MESSAGE: &str = "message";
const CLOSE: &str = "close";

pub(super) struct PortListeners {
    on_message: Closure<dyn Fn(MessageEvent)>,
    on_close: Closure<dyn Fn()>,
}

impl PortListeners {
    pub(super) fn new<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        transport: WeakTransport<PostMessageDriver<R>>,
    ) -> Self {
        let close_transport = transport.clone();
        // A post during receive can synchronously invoke this listener again.
        let buffers = RefCell::new(BufferPool::default());

        Self {
            on_message: Closure::new(move |event: MessageEvent| {
                Self::handle_message(&transport, &buffers, &event.data());
            }),
            on_close: Closure::new(move || {
                if let Some(transport) = close_transport.upgrade() {
                    let driver = transport.driver();

                    driver.state().handle_close(driver);
                }
            }),
        }
    }

    pub(super) fn listen_for_close(&self, target: &MessageTarget) -> Result<(), JsValue> {
        target.add_event_listener_with_callback(CLOSE, self.on_close.as_ref().unchecked_ref())
    }

    pub(super) fn listen_for_messages(&self, target: &MessageTarget) -> Result<(), JsValue> {
        target.add_event_listener_with_callback(MESSAGE, self.on_message.as_ref().unchecked_ref())
    }

    pub(super) fn detach(&self, target: &MessageTarget) {
        let _ = target
            .remove_event_listener_with_callback(CLOSE, self.on_close.as_ref().unchecked_ref());
        let _ = target
            .remove_event_listener_with_callback(MESSAGE, self.on_message.as_ref().unchecked_ref());
    }

    fn handle_message<R: DriverCapabilities<TransportKind = WorkerFamily>>(
        transport: &WeakTransport<PostMessageDriver<R>>,
        buffers: &RefCell<BufferPool>,
        data: &JsValue,
    ) {
        let Some(active_transport) = transport.upgrade() else {
            return;
        };
        let driver = active_transport.driver();

        match PortControl::parse(data) {
            Some(PortControl::Received) => driver.state().handle_batch_receival(driver),
            Some(PortControl::Disconnected(reason)) => {
                driver.state().handle_peer_disconnect(driver, reason);
            }
            None => {
                let Some(payload) = Self::to_bytes(data) else {
                    return;
                };

                driver.state().handle_batch(driver, || {
                    let length = payload.length() as usize;
                    let batch = buffers
                        .borrow_mut()
                        .create_record(length, |batch| payload.copy_to(batch));

                    transport.receive(batch);
                });
            }
        }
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
