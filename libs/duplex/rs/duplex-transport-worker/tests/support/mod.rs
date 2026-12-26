// Link the intrinsics required by the Node runner even for local pairs.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen as _;

#[cfg(feature = "local")]
pub mod local;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
pub mod process;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
pub mod web;
