// CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node tests/support/run.mjs" \
// cargo test -p duplex-client-driver-websocket --target wasm32-unknown-unknown --test roundtrip
// The runner starts the native `websocket-provider` example and passes its URL to the test.

#![cfg(target_arch = "wasm32")]

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_websocket::{BrowserConnector, ClientOptions};
use duplex_core::ErrorCode;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_transport::TransportOptions;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
async fn should_exchange_requests_with_a_native_provider() -> Result<(), String> {
    let process = js_sys::Reflect::get(&js_sys::global(), &"process".into()).unwrap();
    let env = js_sys::Reflect::get(&process, &"env".into()).unwrap();
    let url = js_sys::Reflect::get(&env, &"DUPLEX_PROVIDER_URL".into())
        .unwrap()
        .as_string()
        .expect("tests/support/run.mjs supplies DUPLEX_PROVIDER_URL");
    let prepared =
        BrowserConnector::prepare(&url, &ClientOptions::default(), TransportOptions::default())
            .map_err(|error| error.to_string())?;
    let user = Client::<User, _>::new(prepared.transport(), ChannelOptions::default())
        .connect()
        .map_err(|error| format!("{error:?}"))?;
    let transport = prepared.start().map_err(|error| format!("{error:?}"))?;

    for a in 0..3 {
        let sum = user
            .send(&Add { a, b: 40 })
            .map_err(|error| format!("{error:?}"))?
            .await;

        if sum != Ok(a + 40) {
            return Err(format!("unexpected sum: {sum:?}"));
        }
    }

    transport
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::ClosedChannel);
    if user.close_event().await != ErrorCode::ClosedChannel {
        return Err("unexpected close reason".into());
    }

    Ok(())
}
