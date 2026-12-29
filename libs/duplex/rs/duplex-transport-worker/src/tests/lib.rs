// The Node runner needs wasm-bindgen intrinsics even for the featureless test binary.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen as _;

#[cfg(all(feature = "web", not(target_arch = "wasm32")))]
#[path = "support/lib.rs"]
mod support;
