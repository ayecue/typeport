use std::collections::BTreeMap;
use std::env::consts::EXE_SUFFIX;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::ClientChannel;
use duplex_client_driver_stream::{ClientStream, StreamDriver};
use duplex_transport_worker::process::{Command, Process, StderrMode};
use tokio::sync::mpsc;

use super::protocol::work_client::{Environment, Parent, ParentChannel, ParentRouter};
use super::waiter::Waiter;

pub type ParentChannelOf = ClientChannel<Parent, StreamDriver<ClientStream>>;

/// The `process-worker` example, which Cargo builds for the tests.
pub struct TestWorker;

impl TestWorker {
    pub fn path() -> &'static Path {
        static PATH: OnceLock<PathBuf> = OnceLock::new();

        PATH.get_or_init(Self::copy_executable)
    }

    /// Cargo replaces the example executable on every build, even an up-to-date one, so a concurrent build can make it
    /// unavailable to another test process.
    fn copy_executable() -> PathBuf {
        let target_folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
        let build_lock = File::create(target_folder.join("process-worker.lock"))
            .expect("the build lock file opens");

        build_lock.lock().expect("the build lock is acquired");

        let executable = Self::build();
        let executable_content = fs::read(&executable).expect("the test worker is readable");
        let mut content_hasher = DefaultHasher::new();

        executable_content.hash(&mut content_hasher);

        let copy_name = format!("process-worker-{:016x}", content_hasher.finish());
        let copy = target_folder.join(format!("{copy_name}{EXE_SUFFIX}"));

        if !copy.exists() {
            let temporary_copy = target_folder.join(format!("{copy_name}.partial"));

            fs::write(&temporary_copy, &executable_content).expect("the test worker is copied");
            fs::set_permissions(
                &temporary_copy,
                fs::metadata(&executable)
                    .expect("the test worker exists")
                    .permissions(),
            )
            .expect("the copy is executable");
            fs::rename(&temporary_copy, &copy).expect("the temporary copy is renamed");
        }

        copy
    }

    /// Ask Cargo for the executable path because the target layout varies.
    fn build() -> PathBuf {
        let cargo = std::env::var_os("CARGO").expect("Cargo, which runs the tests, sets CARGO");
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let output = std::process::Command::new(cargo)
            .args([
                "build",
                "-j2",
                "--features",
                "host,child",
                "--example",
                "process-worker",
                "--message-format=json-render-diagnostics",
            ])
            .arg("--target-dir")
            .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap())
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
                    && message["target"]["name"] == "process-worker"
            })
            .find_map(|message| message["executable"].as_str().map(PathBuf::from))
            .expect("Cargo reports the test worker's executable")
    }

    pub fn command() -> Command {
        Command::new(Self::path())
    }

    pub fn start(
        command: Command,
        options: ChannelOptions,
    ) -> (Process<StreamDriver<ClientStream>>, ParentChannelOf) {
        let owner = command
            .prepare(ClientStream)
            .expect("the worker is prepared");
        let channel = Self::open(owner.transport(), options);

        assert_eq!(channel.connection(), None);

        let process = owner.start().expect("the transport starts");

        (process, channel)
    }

    /// A worker whose standard error lines reach the returned receiver.
    pub fn spawn_with_stderr_lines(
        options: ChannelOptions,
    ) -> (
        Process<StreamDriver<ClientStream>>,
        ParentChannelOf,
        mpsc::UnboundedReceiver<String>,
    ) {
        let (lines, line_receiver) = mpsc::unbounded_channel();
        let command = Self::command().set_stderr(StderrMode::capture_lines(move |line| {
            let _ = lines.send(line.to_owned());
        }));
        let (process, channel) = Self::start(command, options);

        (process, channel, line_receiver)
    }

    /// Names are uppercase because Windows environment variables are case-insensitive.
    pub async fn read_environment(command: Command) -> BTreeMap<String, String> {
        let (process, channel) = Self::start(command, ChannelOptions::default());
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

    pub fn open(
        transport: &duplex_transport::Transport<StreamDriver<ClientStream>>,
        options: ChannelOptions,
    ) -> ParentChannelOf {
        let mut channel = duplex_client::Client::<Parent, _>::new(transport, options);

        Waiter.attach(&mut channel);

        channel.connect().unwrap()
    }
}
