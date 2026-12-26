#[cfg(not(target_arch = "wasm32"))]
#[path = "../buffers.rs"]
mod buffers;
#[cfg(not(target_arch = "wasm32"))]
mod console_window;
#[cfg(not(target_arch = "wasm32"))]
mod handler;
#[cfg(not(target_arch = "wasm32"))]
mod settings;
#[cfg(not(target_arch = "wasm32"))]
mod sleeper;
#[cfg(not(target_arch = "wasm32"))]
mod thread_state;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "../protocol/work_provider.generated.rs"]
#[cfg(not(target_arch = "wasm32"))]
mod work_provider;

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    use std::io;

    use console_window::ConsoleWindow;
    use duplex_channel::ChannelOptions;
    use duplex_provider_driver_stream::ProviderStream;
    use handler::WorkHandler;
    use settings::Settings;
    use work_provider::{Worker, WorkerRouter};

    let settings = Settings::read();

    if settings.is_window_report_active {
        eprintln!("console window: {}", ConsoleWindow::detect());
    }

    duplex_transport_worker::process::Worker::new()
        .set_panic_policy(settings.panic_policy)
        .reserve_stdout(settings.is_stdout_for_transport)
        .serve(ProviderStream, |transport| {
            let mut channel =
                duplex_provider::Provider::<Worker, _>::new(transport, ChannelOptions::default());
            let relay = duplex_tokio::LocalCaller::serve(channel.weak_channel());

            WorkHandler::start(relay)?.attach(&mut channel);

            let channel = channel.listen().map_err(io::Error::other)?;

            Ok(async move {
                channel.close_event().await;

                Ok::<_, io::Error>(())
            })
        })
}
