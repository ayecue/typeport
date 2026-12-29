//! ChaCha20-Poly1305, from `ring` except on WebAssembly, where building `ring` needs a C compiler for that target.

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod wasm;

#[cfg(not(target_family = "wasm"))]
pub(super) use native::Cipher;
#[cfg(target_family = "wasm")]
pub(super) use wasm::Cipher;
