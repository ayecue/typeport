use std::cell::RefCell;

use duplex_core::ErrorCode;
use duplex_transport::{Driver, FailureCategory, WeakTransport};
use typecast_stream::BufferPool;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{BinaryType, CloseEvent, MessageEvent, WebSocket};

const NORMAL_CLOSURE: u16 = 1000;

/// Owns a socket and its event handlers for one transport.
pub(super) struct ActiveSocket {
    socket: WebSocket,
    on_open: Closure<dyn Fn()>,
    on_message: Closure<dyn Fn(MessageEvent)>,
    on_close: Closure<dyn Fn(CloseEvent)>,
    on_error: Closure<dyn Fn()>,
}

impl ActiveSocket {
    pub(super) fn new<D: Driver>(
        socket: WebSocket,
        transport: WeakTransport<D>,
        max_batch: usize,
    ) -> Self {
        let on_open = Closure::new({
            let transport = transport.clone();

            move || transport.resume_writes()
        });
        let on_close = Closure::new({
            let transport = transport.clone();

            move |event: CloseEvent| {
                if event.was_clean() {
                    transport.handle_end_of_stream();
                } else {
                    transport.handle_disconnect();
                }
            }
        });
        let on_error = Closure::new({
            let transport = transport.clone();

            move || transport.handle_disconnect()
        });

        Self {
            socket,
            on_open,
            on_message: Self::create_message_handler(transport, max_batch),
            on_close,
            on_error,
        }
    }

    fn create_message_handler<D: Driver>(
        transport: WeakTransport<D>,
        max_batch: usize,
    ) -> Closure<dyn Fn(MessageEvent)> {
        let buffers = RefCell::new(BufferPool::default());

        Closure::new(move |event: MessageEvent| {
            let Ok(payload) = event.data().dyn_into::<js_sys::ArrayBuffer>() else {
                return;
            };
            let payload = js_sys::Uint8Array::new(&payload);
            let length = payload.length() as usize;

            if length > max_batch {
                transport.handle_failure(ErrorCode::Overload, FailureCategory::Framing);

                return;
            }

            let batch = buffers
                .borrow_mut()
                .create_record(length, |batch| payload.copy_to(batch));

            transport.receive(batch);
        })
    }

    pub(super) fn install_handlers(&self) {
        self.socket.set_binary_type(BinaryType::Arraybuffer);
        self.socket
            .set_onopen(Some(self.on_open.as_ref().unchecked_ref()));
        self.socket
            .set_onmessage(Some(self.on_message.as_ref().unchecked_ref()));
        self.socket
            .set_onclose(Some(self.on_close.as_ref().unchecked_ref()));
        self.socket
            .set_onerror(Some(self.on_error.as_ref().unchecked_ref()));
    }

    pub(super) fn socket(&self) -> &WebSocket {
        &self.socket
    }

    pub(super) fn is_usable(socket: &WebSocket) -> bool {
        matches!(
            socket.ready_state(),
            WebSocket::CONNECTING | WebSocket::OPEN
        )
    }

    pub(super) fn close_socket(socket: &WebSocket) {
        if Self::is_usable(socket) {
            let _ = socket.close_with_code(NORMAL_CLOSURE);
        }
    }
}

impl Drop for ActiveSocket {
    fn drop(&mut self) {
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        self.socket.set_onerror(None);
        Self::close_socket(&self.socket);
    }
}
