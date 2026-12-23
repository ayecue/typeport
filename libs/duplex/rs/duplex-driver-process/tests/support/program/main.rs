mod console_window;
mod handler;
mod settings;
mod sleeper;
mod thread_state;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "../protocol/work_provider.generated.rs"]
mod work_provider;

use std::io;
use std::process::ExitCode;

use console_window::ConsoleWindow;
use duplex_core::{Channel, ChannelOptions};
use duplex_tokio::LocalCaller;
use handler::WorkHandler;
use settings::Settings;
use work_provider::{Worker, WorkerRouter};

fn main() -> ExitCode {
    let settings = Settings::read();

    if settings.is_window_report_active {
        eprintln!("console window: {}", ConsoleWindow::detect());
    }

    duplex_driver_process::Worker::new()
        .panic_policy(settings.panic_policy)
        .reserve_stdout(settings.is_stdout_for_transport)
        .serve(|transport| async move {
            let channel = Channel::<Worker, _>::new(&transport, ChannelOptions::default());
            let relay = LocalCaller::serve(channel.clone());

            WorkHandler::start(relay)?.attach(&channel);
            channel.close_event().await;

            Ok::<_, io::Error>(())
        })
}
