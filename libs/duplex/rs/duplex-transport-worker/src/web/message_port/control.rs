use duplex_core::ErrorCode;
use wasm_bindgen::JsCast;
use wasm_bindgen::convert::TryFromJsValue;
use wasm_bindgen::prelude::*;

/// Local port messages shared with the TypeScript worker driver.
pub(super) enum PortControl {
    Received,
    Disconnected(ErrorCode),
}

impl PortControl {
    const DISCONNECT_TAG: &str = "duplex:disconnected";
    const RECEIVE_TAG: &str = "duplex:received";

    pub(super) fn parse(data: &JsValue) -> Option<Self> {
        if data == Self::RECEIVE_TAG {
            return Some(Self::Received);
        }

        let control = data.dyn_ref::<js_sys::Array>()?;

        if control.get(0) != Self::DISCONNECT_TAG {
            return None;
        }

        let code = control.get(1);
        let reason = u32::try_from_js_value_ref(&code)
            .filter(|value| code == *value)
            .and_then(|value| ErrorCode::try_from(value).ok());

        Some(Self::Disconnected(
            reason.unwrap_or(ErrorCode::ConnectionLoss),
        ))
    }

    pub(super) fn encode(&self) -> JsValue {
        match self {
            Self::Received => JsValue::from_str(Self::RECEIVE_TAG),
            Self::Disconnected(reason) => js_sys::Array::of2(
                &JsValue::from_str(Self::DISCONNECT_TAG),
                &JsValue::from(*reason as u32),
            )
            .into(),
        }
    }
}
