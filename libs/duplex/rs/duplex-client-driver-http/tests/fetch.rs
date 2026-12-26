#![cfg(target_arch = "wasm32")]

use std::cell::Cell;
use std::rc::Rc;

use duplex_client_driver_http::{
    ByteStream, HttpDriver, HttpOptions, RECEIVED_HEADER, TRANSPORT_HEADER,
};
use duplex_core::{ErrorCode, Role};
use duplex_relay::{Relay, RelayError};
use duplex_transport::{Driver, Submission, Transport};
use js_sys::{Promise, Reflect};
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::wasm_bindgen_test;
use web_sys::{Request, RequestCache, Response};

#[wasm_bindgen_test]
async fn should_read_fetch_streams_and_reject_a_truncated_record() {
    let global = js_sys::global();
    let key = JsValue::from_str("fetch");
    let prior = Reflect::get(&global, &key).unwrap();
    let count = Rc::new(Cell::new(0));
    let calls = Rc::clone(&count);
    let fetch = Closure::<dyn Fn(Request) -> Promise>::new(move |request: Request| {
        let id = "0123456789abcdef0123456789abcdef";

        assert_eq!(
            request.headers().get(RECEIVED_HEADER).unwrap().as_deref(),
            Some("0")
        );

        let response = if calls.get() == 0 {
            assert_eq!(request.method(), "POST");
            assert_eq!(request.cache(), RequestCache::Default);
            assert!(!request.headers().has(TRANSPORT_HEADER).unwrap());

            let response = Response::new().unwrap();

            response.headers().set(TRANSPORT_HEADER, id).unwrap();

            response
        } else {
            assert_eq!(request.method(), "GET");
            assert_eq!(request.cache(), RequestCache::NoStore);
            assert_eq!(request.url(), "https://example.test/duplex/stream?x=1");
            assert_eq!(
                request.headers().get(TRANSPORT_HEADER).unwrap().as_deref(),
                Some(id)
            );

            let response = Response::new_with_opt_u8_array(Some(&mut [0, 2, 1])).unwrap();

            response
                .headers()
                .set("content-type", "application/octet-stream")
                .unwrap();

            response
        };

        calls.update(|n| n + 1);

        Promise::resolve::<JsValue>(response.as_ref())
    });

    Reflect::set(&global, &key, fetch.as_ref()).unwrap();

    let options = HttpOptions::new("https://example.test/duplex?x=1");
    let driver = HttpDriver::<ByteStream>::new(options).unwrap();
    let owner = Transport::prepare(driver, duplex_transport::TransportOptions::default());
    let result = Relay::try_spawn_channel(owner.transport(), 7, Role::Client, |_| {
        panic!("unexpected port")
    });

    assert!(matches!(result, Err(RelayError::UntrackedDriver)));
    assert!(!owner.transport().has_channel(7, Role::Client));
    assert_eq!(count.get(), 0);

    let transport = owner.start().unwrap();

    assert!(matches!(
        transport.driver().submit(vec![42].into(), 1),
        Submission::Untracked
    ));
    for _ in 0..50 {
        if transport.end_reason().is_some() {
            break;
        }

        JsFuture::from(Promise::resolve(&JsValue::UNDEFINED))
            .await
            .unwrap();
    }

    Reflect::set(&global, &key, &prior).unwrap();
    assert_eq!(count.get(), 2);
    assert_eq!(transport.end_reason(), Some(ErrorCode::MalformedMessage));
}
