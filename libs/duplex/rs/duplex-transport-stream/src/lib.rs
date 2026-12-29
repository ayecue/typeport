#![cfg(not(target_arch = "wasm32"))]

mod driver;
mod options;
#[cfg(feature = "stdio")]
mod stdio;

pub use driver::{StreamDriver, StreamFamily};
pub use options::StreamOptions;

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
