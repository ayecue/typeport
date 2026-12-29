use wasm_bindgen::prelude::*;
use web_sys::WebSocket;

#[wasm_bindgen(module = "/tests/support/socket.js")]
extern "C" {
    #[wasm_bindgen(extends = WebSocket)]
    #[derive(Clone)]
    pub type MockSocket;

    #[wasm_bindgen(static_method_of = MockSocket, js_name = reportFailure)]
    fn report_failure(message: &str);

    #[wasm_bindgen(static_method_of = MockSocket, js_name = create)]
    fn create_raw(initial_state: u16) -> MockSocket;

    #[wasm_bindgen(static_method_of = MockSocket, js_name = installGlobalConstructor)]
    pub fn install_global_constructor();

    #[wasm_bindgen(static_method_of = MockSocket, js_name = createdCount)]
    pub fn created_count() -> u32;

    #[wasm_bindgen(static_method_of = MockSocket, js_name = lastCreated)]
    pub fn last_created() -> MockSocket;

    #[wasm_bindgen(method)]
    pub fn open(this: &MockSocket);

    #[wasm_bindgen(method, js_name = deliverBinary)]
    pub fn deliver_binary(this: &MockSocket, bytes: &[u8]);

    #[wasm_bindgen(method, js_name = deliverText)]
    pub fn deliver_text(this: &MockSocket, text: &str);

    #[wasm_bindgen(method, js_name = closeClean)]
    pub fn close_clean(this: &MockSocket);

    #[wasm_bindgen(method, js_name = closeUnclean)]
    pub fn close_unclean(this: &MockSocket);

    #[wasm_bindgen(method, js_name = triggerError)]
    pub fn trigger_error(this: &MockSocket);

    #[wasm_bindgen(method, js_name = setBufferedAmount)]
    pub fn set_buffered_amount(this: &MockSocket, value: u32);

    #[wasm_bindgen(method, js_name = setFailSend)]
    pub fn set_fail_send(this: &MockSocket, value: bool);

    #[wasm_bindgen(method, js_name = hasListeners)]
    pub fn has_listeners(this: &MockSocket) -> bool;

    #[wasm_bindgen(method, js_name = sentCount)]
    pub fn sent_count(this: &MockSocket) -> u32;

    #[wasm_bindgen(method, js_name = closedCodeValue)]
    pub fn closed_code(this: &MockSocket) -> i32;

    #[wasm_bindgen(method, js_name = binaryTypeValue)]
    pub fn binary_type(this: &MockSocket) -> String;
}

impl MockSocket {
    pub fn create(initial_state: u16) -> Self {
        std::panic::set_hook(Box::new(|info| Self::report_failure(&info.to_string())));

        Self::create_raw(initial_state)
    }
}
