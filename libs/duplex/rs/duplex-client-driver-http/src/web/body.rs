use duplex_core::ErrorCode;
use js_sys::{Reflect, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortController, ReadableStreamDefaultReader};

pub(super) struct Cancellation(pub(super) AbortController);

impl Drop for Cancellation {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(crate) struct Body {
    pub(super) reader: Option<ReadableStreamDefaultReader>,
    pub(super) _abort: Cancellation,
}

impl Body {
    pub(crate) async fn next(&mut self) -> Result<Option<Vec<u8>>, ErrorCode> {
        let Some(reader) = &self.reader else {
            return Ok(None);
        };
        let item = JsFuture::from(reader.read())
            .await
            .map_err(|_| ErrorCode::ConnectionLoss)?;

        if Reflect::get(&item, &"done".into())
            .ok()
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            return Ok(None);
        }

        let bytes = Reflect::get(&item, &"value".into())
            .and_then(JsCast::dyn_into::<Uint8Array>)
            .map_err(|_| ErrorCode::ConnectionLoss)?;

        Ok(Some(bytes.to_vec()))
    }
}
