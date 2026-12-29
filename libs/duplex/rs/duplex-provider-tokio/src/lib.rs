#![cfg(not(target_arch = "wasm32"))]

mod acceptor;
mod server;

pub use acceptor::Acceptor;
pub use server::Server;

#[cfg(test)]
#[path = "tests/support/shared.rs"]
mod test_support;
