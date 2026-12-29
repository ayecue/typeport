use std::time::{Duration, Instant};

use duplex_channel::ChannelOptions;
use duplex_test_support::local::LocalRuntime;
use duplex_transport_worker::process::StderrMode;
use tokio::sync::mpsc;

use crate::support::process::protocol::work_client::{Block, ParentChannel};
use crate::support::process::worker::TestWorker;

#[test]
fn should_bound_stdin_shutdown_by_the_grace_period() {
    use crate::support::process::input::{BlockedInput, BusyChild};

    LocalRuntime::run(async {
        let (_writer, reader) = tokio::io::duplex(16);
        let process = duplex_transport_worker::process::PreparedProcess::adopt(
            duplex_client_driver_stream::ClientStream,
            BusyChild::default(),
            reader,
            BlockedInput,
            None,
            StderrMode::Null,
            duplex_transport::TransportOptions::default(),
        )
        .start()
        .unwrap();
        let exit = tokio::time::timeout(
            Duration::from_secs(1),
            process.stop(Duration::from_millis(20)),
        )
        .await
        .unwrap()
        .unwrap();

        assert!(exit.is_kill);
    });
}

#[test]
fn should_drain_fragmented_output_before_closing_stdin() {
    use duplex_core::{CORE, ErrorCode, Protocol, Role};
    use duplex_test_support::fixtures::calculator_provider::{
        Calculation, Calculator, Phase, Progress,
    };
    use duplex_test_support::frames::{Frame, Slice, Version};
    use duplex_transport::frame::CORE_MAJOR;
    use duplex_transport_worker::process::PreparedProcess;
    use tokio::io::AsyncReadExt;

    use crate::support::process::input::InputCapture;

    LocalRuntime::run(async {
        let (sender, received) = tokio::sync::oneshot::channel();
        let owner = PreparedProcess::spawn_thread(
            duplex_provider_driver_stream::ProviderStream,
            "stdin",
            move |mut input, _output| {
                LocalRuntime::run(async {
                    let mut bytes = Vec::new();

                    input.read_to_end(&mut bytes).await.unwrap();

                    let _ = sender.send(bytes);
                });
            },
            duplex_transport::TransportOptions::default(),
        )
        .unwrap();
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();

        let process = owner.start().unwrap();

        process.transport().downgrade().receive(
            Slice {
                core: CORE_MAJOR,
                channel: Calculation::CHANNEL_ID,
                sender: Role::Client as u8,
                connection: 0,
                frames: vec![Frame::Open {
                    id: 7,
                    core: Version {
                        major: CORE.major,
                        minor: CORE.minor,
                    },
                    protocol: Version { major: 1, minor: 1 },
                    fingerprint: Calculation::VERSIONS[1].fingerprint,
                    payload: Vec::new(),
                }],
            }
            .encode(),
        );
        process.transport().drain().await.unwrap();
        assert!(channel.connection().is_some());

        let bytes = 512 * 1024;

        channel
            .send(&Progress {
                phase: Phase::Final,
                done_share: None,
                steps: Vec::new().into(),
                counts: std::collections::BTreeMap::new(),
                note: Some(Some("x".repeat(bytes).into())),
                eta: None,
            })
            .unwrap();

        let exit = process.stop(Duration::from_secs(3)).await.unwrap();

        assert!(!exit.is_kill);

        let frames = InputCapture::decode_frames(&received.await.unwrap());

        assert!(
            matches!(frames.as_slice(), [.., Frame::Fragment { is_last: true, .. }, Frame::Close { reason }] if *reason == ErrorCode::ClosedChannel as u32)
        );

        let mut payload = Vec::new();

        for frame in frames {
            if let Frame::Fragment { bytes, .. } = frame {
                payload.extend(bytes);
            }
        }

        assert!(
            payload
                .split(|&byte| byte != b'x')
                .any(|run| run.len() == bytes)
        );
    });
}

#[test]
fn should_kill_a_worker_whose_handler_blocks_its_transport_once_the_grace_period_ends() {
    LocalRuntime::run(async {
        let (lines, mut line_receiver) = mpsc::unbounded_channel();
        let (process, channel) = TestWorker::start(
            TestWorker::command().set_stderr(StderrMode::capture_lines(move |line| {
                let _ = lines.send(line.to_owned());
            })),
            ChannelOptions::default(),
        );
        let _call = channel
            .send_block(&Block {
                milliseconds: 0,
                on_handler_thread: false,
            })
            .expect("the call is sent");

        assert_eq!(line_receiver.recv().await.as_deref(), Some("block"));

        let grace = Duration::from_millis(200);
        let start = Instant::now();
        let exit = process.stop(grace).await.expect("the worker stops");
        let stop_time = start.elapsed();

        assert!(exit.is_kill, "{exit}");
        assert!(
            stop_time >= grace && stop_time < grace + Duration::from_secs(1),
            "{stop_time:?}"
        );
    });
}

#[test]
fn should_let_a_worker_exit_by_itself_within_the_grace_period() {
    LocalRuntime::run(async {
        let (process, _channel) =
            TestWorker::start(TestWorker::command(), ChannelOptions::default());
        let start = Instant::now();
        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        assert!(!exit.is_kill, "{exit}");
        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
        assert!(start.elapsed() < Duration::from_secs(1));
    });
}

#[test]
fn should_let_a_worker_exit_at_the_end_of_its_input_while_a_handler_thread_blocks() {
    LocalRuntime::run(async {
        let (lines, mut line_receiver) = mpsc::unbounded_channel();
        let (process, channel) = TestWorker::start(
            TestWorker::command().set_stderr(StderrMode::capture_lines(move |line| {
                let _ = lines.send(line.to_owned());
            })),
            ChannelOptions::default(),
        );
        let _call = channel
            .send_block(&Block {
                milliseconds: 0,
                on_handler_thread: true,
            })
            .expect("the call is sent");

        assert_eq!(line_receiver.recv().await.as_deref(), Some("block"));

        let start = Instant::now();
        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        assert!(!exit.is_kill, "{exit}");
        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
        assert!(start.elapsed() < Duration::from_secs(1));
    });
}
