use wasm_bindgen::prelude::*;
use web_sys::EventTarget;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(extends = EventTarget)]
    #[derive(Clone)]
    pub type MessageTarget;

    #[wasm_bindgen(method, structural, catch, js_name = start)]
    pub(crate) fn start_port(this: &MessageTarget) -> Result<(), JsValue>;

    #[wasm_bindgen(method, structural, catch, js_name = postMessage)]
    pub(crate) fn post_message_with_transfer(
        this: &MessageTarget,
        message: &JsValue,
        transfer: &JsValue,
    ) -> Result<(), JsValue>;

    #[wasm_bindgen(method, structural, catch, js_name = postMessage)]
    pub(crate) fn post_message(this: &MessageTarget, message: &JsValue) -> Result<(), JsValue>;
}
