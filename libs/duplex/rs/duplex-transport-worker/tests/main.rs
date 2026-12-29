// Run the browser tests in Node:
// CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER="node tests/support/web/run.mjs" \
// cargo test -p duplex-transport-worker --target wasm32-unknown-unknown --features worker,security
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod bootstrap;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod environment;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod exit;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod health;
#[cfg(all(feature = "worker", target_arch = "wasm32"))]
mod host;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod in_process;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod kill;
#[cfg(feature = "local")]
mod local;
#[cfg(all(feature = "port", not(target_arch = "wasm32")))]
mod port;
#[cfg(all(feature = "local", feature = "port", not(target_arch = "wasm32")))]
mod relay;
#[cfg(not(target_arch = "wasm32"))]
mod rs;
#[cfg(all(feature = "web", target_arch = "wasm32"))]
mod startup;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod stderr;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod stdout;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod stop;
mod support;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod thread;
#[cfg(all(feature = "host", feature = "child", not(target_arch = "wasm32")))]
mod window;
