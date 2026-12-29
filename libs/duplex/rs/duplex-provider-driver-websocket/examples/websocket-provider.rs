#[cfg(not(target_arch = "wasm32"))]
mod native {
    use duplex_provider_driver_websocket::{OriginPolicy, ProviderOptions, WebSocketListener};
    use duplex_test_support::fixtures::CalculatorService;

    pub struct CalculatorExample;

    impl CalculatorExample {
        pub async fn serve() {
            let origin = std::env::var("ALLOW_ORIGIN").map_or_else(
                |_| OriginPolicy::default(),
                |origin| match origin.as_str() {
                    "*" => OriginPolicy::Any,
                    _ => OriginPolicy::Exact(origin),
                },
            );
            let options = ProviderOptions::default().with_origin(origin);
            let mut server = WebSocketListener::bind("127.0.0.1:0", options)
                .await
                .expect("the WebSocket server listens");

            println!("listening ws://{}/duplex", server.local_addr());
            while let Some(owner) = server.accept().await {
                CalculatorService::serve(owner.transport().clone());
                owner.start().expect("the transport starts");
            }
        }
    }
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    duplex_test_support::local::LocalRuntime::run_until_eof(native::CalculatorExample::serve());
}
