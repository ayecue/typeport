use duplex_core::ErrorCode;
use http::{Method, Request, Response, header};
use js_sys::{Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortController, Headers, ReadableStreamDefaultReader, RequestCache, RequestInit,
    RequestRedirect,
};

use super::Body;
use super::body::Cancellation;
use crate::{HttpOptions, OptionsError, TRANSPORT_HEADER};

pub(crate) struct Connector(Function);

impl Connector {
    pub(crate) fn new(_: HttpOptions) -> Result<Self, OptionsError> {
        Reflect::get(&js_sys::global(), &"fetch".into())
            .and_then(JsCast::dyn_into::<Function>)
            .map(Self)
            .map_err(|_| OptionsError::FetchUnavailable)
    }

    pub(crate) async fn send(
        &self,
        request: Request<Vec<u8>>,
    ) -> Result<Response<Body>, ErrorCode> {
        self.fetch(request)
            .await
            .map_err(|_| ErrorCode::ConnectionLoss)
    }

    async fn fetch(&self, request: Request<Vec<u8>>) -> Result<Response<Body>, JsValue> {
        let abort = Cancellation(AbortController::new()?);
        let init = RequestInit::new();
        let headers = Headers::new()?;

        for (name, value) in request.headers() {
            headers.set(
                name.as_str(),
                value.to_str().map_err(|_| JsValue::UNDEFINED)?,
            )?;
        }

        init.set_headers_headers(&headers);
        init.set_signal(Some(&abort.0.signal()));
        init.set_redirect(RequestRedirect::Error);
        init.set_method(request.method().as_str());
        if request.method() == Method::POST {
            init.set_body(&Uint8Array::from(request.body().as_slice()));
        } else {
            // Chrome also bypasses the CORS preflight cache on no-store POSTs.
            init.set_cache(RequestCache::NoStore);
        }

        let request = web_sys::Request::new_with_str_and_init(&request.uri().to_string(), &init)?;
        // A host wrapper can throw synchronously before returning a promise.
        let promise = self
            .0
            .call1(&js_sys::global(), &request)?
            .dyn_into::<Promise>()?;
        let response = JsFuture::from(promise)
            .await?
            .dyn_into::<web_sys::Response>()?;
        let mut builder = Response::builder().status(response.status());

        for name in [TRANSPORT_HEADER, header::CONTENT_TYPE.as_str()] {
            if let Some(value) = response.headers().get(name)? {
                builder = builder.header(name, value);
            }
        }

        let reader = response
            .body()
            .map(|stream| {
                stream
                    .get_reader()
                    .dyn_into::<ReadableStreamDefaultReader>()
            })
            .transpose()?;

        builder
            .body(Body {
                reader,
                _abort: abort,
            })
            .map_err(|_| JsValue::UNDEFINED)
    }
}
