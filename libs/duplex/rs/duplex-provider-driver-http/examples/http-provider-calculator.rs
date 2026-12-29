#[cfg(not(target_arch = "wasm32"))]
use duplex_provider_driver_http::{
    ByteStream, DownstreamMode, EventStream, HttpOptions, HttpServer, LongPoll,
};
#[cfg(not(target_arch = "wasm32"))]
use duplex_test_support::fixtures::CalculatorService;
#[cfg(not(target_arch = "wasm32"))]
use duplex_test_support::local::LocalRuntime;

#[cfg(not(target_arch = "wasm32"))]
struct CalculatorExample;

#[cfg(not(target_arch = "wasm32"))]
impl CalculatorExample {
    async fn serve<M: DownstreamMode>() {
        let options = HttpOptions {
            allow_origin: std::env::var("ALLOW_ORIGIN").ok(),
            ..HttpOptions::default()
        };
        let server = HttpServer::<M>::bind("127.0.0.1:0", options, |transport| {
            CalculatorService::serve(transport.clone());

            Ok::<_, ()>(())
        })
        .await
        .expect("the HTTP server listens");

        println!("listening http://{}/duplex", server.local_addr());
        std::future::pending::<()>().await;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("sse") => LocalRuntime::run_until_eof(CalculatorExample::serve::<EventStream>()),
        Some("stream") => LocalRuntime::run_until_eof(CalculatorExample::serve::<ByteStream>()),
        _ => LocalRuntime::run_until_eof(CalculatorExample::serve::<LongPoll>()),
    }
}

#[cfg(target_arch = "wasm32")]
fn main() -> Result<(), &'static str> {
    Err("The HTTP listener requires a native target")
}
