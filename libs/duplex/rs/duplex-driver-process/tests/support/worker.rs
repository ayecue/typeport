use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, HealthCheck, HealthCheckSetting};
use duplex_driver_process::{Command, Process};
use duplex_driver_stream::StreamDriver;

use super::protocol::work_client::{Environment, Parent, ParentChannel, ParentRouter};
use super::waiter::Waiter;

pub type ParentChannelOf = Channel<Parent, StreamDriver>;

/// The `test-worker` example, which Cargo builds for the tests.
pub struct TestWorker;

impl TestWorker {
    pub const CLOSE_WINDOW: Duration = Duration::from_millis(150);
    pub const HEALTH_CHECK: Duration = Duration::from_millis(50);

    pub fn path() -> &'static Path {
        static PATH: OnceLock<PathBuf> = OnceLock::new();

        PATH.get_or_init(Self::build)
    }

    /// Asks Cargo for the example's executable, building it when it is out of date, since its folder differs between
    /// Cargo's target folder layouts. The example's build activates the same dev-dependency on this crate, with
    /// `host` and `worker`, as the tests' build, so both share one build of the library.
    fn build() -> PathBuf {
        let cargo = std::env::var_os("CARGO").expect("Cargo, which runs the tests, sets CARGO");
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let output = std::process::Command::new(cargo)
            .args([
                "build",
                "--example",
                "test-worker",
                "--message-format=json-render-diagnostics",
            ])
            .arg("--manifest-path")
            .arg(&manifest)
            .output()
            .expect("Cargo starts");

        assert!(
            output.status.success(),
            "Cargo can't build the test worker: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        String::from_utf8(output.stdout)
            .expect("Cargo's messages are UTF-8")
            .lines()
            .map(|line| {
                serde_json::from_str::<serde_json::Value>(line).expect("Cargo's messages are JSON")
            })
            .filter(|message| {
                message["reason"] == "compiler-artifact"
                    && message["target"]["name"] == "test-worker"
            })
            .find_map(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("Cargo reports the test worker's executable")
    }

    pub fn command() -> Command {
        Command::new(Self::path())
    }

    pub fn command_with_health_checks() -> Command {
        Self::command().env(
            "WORK_HEALTH_CHECK",
            Self::HEALTH_CHECK.as_millis().to_string(),
        )
    }

    pub fn health_check_options() -> ChannelOptions {
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                interval: Self::HEALTH_CHECK,
                unhealthy_threshold: 1,
                close_threshold: 3,
            })),
            ..ChannelOptions::default()
        }
    }

    /// Names are uppercase because Windows environment variables are case-insensitive.
    pub async fn read_environment(command: Command) -> BTreeMap<String, String> {
        let process = command.spawn().expect("the worker starts");
        let channel = Self::open(&process, ChannelOptions::default());
        let variables = channel
            .send_environment(&Environment {})
            .expect("the call is sent")
            .await
            .expect("the worker responds");

        process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        variables
            .into_iter()
            .map(|variable| (variable.name.to_uppercase(), variable.value))
            .collect()
    }

    pub fn open(process: &Process, options: ChannelOptions) -> ParentChannelOf {
        let channel = Channel::<Parent, _>::new(process.transport(), options);

        Waiter.attach(&channel);

        channel
    }
}
