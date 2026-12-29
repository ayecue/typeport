use std::future::Future;

use wasm_bindgen::prelude::*;

#[wasm_bindgen(
    inline_js = "export function addTask(name, task) { (globalThis.asyncTests ??= []).push([name, task]); }"
)]
extern "C" {
    #[wasm_bindgen(js_name = addTask)]
    fn add_task(name: &str, task: &js_sys::Promise);
}

/// `run.mjs` awaits the future after the synchronous tests. A panic rejects it or ends the process.
pub struct AsyncTest;

impl AsyncTest {
    pub fn run(name: &str, future: impl Future<Output = ()> + 'static) {
        let promise = wasm_bindgen_futures::future_to_promise(async move {
            future.await;

            Ok(JsValue::UNDEFINED)
        });

        add_task(name, promise.unchecked_ref());
    }
}
