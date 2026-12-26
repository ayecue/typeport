use std::cell::Cell;
use std::rc::Rc;

use duplex_client_driver_worker::ClientWorker;
use duplex_transport::{Transport, TransportOptions};
use duplex_transport_worker::{HostError, MessageTarget, PostMessageDriver, WorkerHost};
use wasm_bindgen::prelude::*;
use web_sys::MessagePort;

#[wasm_bindgen(module = "/tests/support/web/worker.js")]
extern "C" {
    pub type WorkerGlobal;

    #[wasm_bindgen(static_method_of = WorkerGlobal)]
    pub fn install();

    #[wasm_bindgen(static_method_of = WorkerGlobal, js_name = dispatch)]
    fn dispatch_message(data: &JsValue, ports: &js_sys::Array);

    #[wasm_bindgen(static_method_of = WorkerGlobal, js_name = readMessage)]
    pub fn read_message(port: &MessagePort) -> JsValue;

    #[wasm_bindgen(extends = MessageTarget)]
    #[derive(Clone)]
    pub type WorkerStub;

    /// `deliver` hands transfers to [`WorkerGlobal`]. `throw` and `error` fail them.
    #[wasm_bindgen(static_method_of = WorkerStub)]
    pub fn create(mode: &str) -> WorkerStub;

    #[wasm_bindgen(method)]
    pub fn fail(this: &WorkerStub);

    #[wasm_bindgen(method, getter)]
    pub fn listeners(this: &WorkerStub) -> u32;

    #[wasm_bindgen(method, getter)]
    pub fn received(this: &WorkerStub) -> js_sys::Array;

    #[wasm_bindgen(method, js_name = getChannels)]
    pub fn channels(this: &WorkerStub, index: u32) -> Vec<u32>;

    #[wasm_bindgen(method, js_name = getPorts)]
    pub fn ports(this: &WorkerStub, index: u32) -> Vec<MessagePort>;
}

impl WorkerGlobal {
    pub fn dispatch<P: AsRef<JsValue>>(channels: &[u32], ports: &[P]) {
        let transferred = js_sys::Array::new();

        for port in ports {
            transferred.push(port.as_ref());
        }

        Self::dispatch_message(&js_sys::Uint32Array::from(channels), &transferred);
    }

    pub fn dispatch_data(data: &JsValue) {
        Self::dispatch_message(data, &js_sys::Array::new());
    }
}

type HostTransport = Transport<PostMessageDriver<ClientWorker>>;

impl WorkerStub {
    /// Retains the transport to observe its end after a failed connection.
    pub fn connect(
        &self,
        ports: &[(u32, MessagePort)],
        retained: &Rc<Cell<Option<HostTransport>>>,
    ) -> Result<WorkerHost<ClientWorker, ()>, HostError<&'static str>> {
        WorkerHost::connect(
            self,
            ports,
            ClientWorker,
            TransportOptions::default(),
            |transport| {
                assert_eq!(self.received().length(), 0);
                retained.set(Some(transport.clone()));

                Ok(())
            },
        )
    }
}
