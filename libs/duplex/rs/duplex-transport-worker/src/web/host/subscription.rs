use duplex_core::ErrorCode;
use duplex_transport::{Driver, WeakTransport};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::MessageTarget;

const ERROR: &str = "error";

pub(super) struct ErrorSubscription {
    worker: MessageTarget,
    listener: Closure<dyn Fn()>,
}

impl ErrorSubscription {
    pub(super) fn install<D: Driver>(
        worker: MessageTarget,
        transport: WeakTransport<D>,
    ) -> Result<Self, JsValue> {
        let subscription = Self {
            worker,
            listener: Closure::new(move || {
                transport.handle_disconnect_with_reason(ErrorCode::Panic);
            }),
        };

        subscription.worker.add_event_listener_with_callback(
            ERROR,
            subscription.listener.as_ref().unchecked_ref(),
        )?;

        Ok(subscription)
    }
}

impl Drop for ErrorSubscription {
    fn drop(&mut self) {
        let _ = self
            .worker
            .remove_event_listener_with_callback(ERROR, self.listener.as_ref().unchecked_ref());
    }
}
