use std::convert::Infallible;
use std::process::Stdio;
use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client_driver_stream::ClientStream;
use duplex_provider_driver_stream::ProviderStream;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, TransportOptions};
use duplex_transport_worker::process::{PanicPolicy, PreparedProcess, StderrMode, Worker};
use tokio::io::AsyncRead;

use crate::support::process::echo::Echo;
use crate::support::process::protocol::work_client::{ParentChannel, Print};
use crate::support::process::protocol::work_provider::{self, WorkerRouter};
use crate::support::process::worker::TestWorker;

#[test]
fn should_serve_a_worker_on_a_thread_of_the_process() {
    LocalRuntime::run(async {
        let owner = PreparedProcess::spawn_thread(
            ClientStream,
            "in-process",
            |reader, writer| {
                let _ = Worker::new()
                    .set_panic_policy(PanicPolicy::Continue)
                    .serve_stream(ProviderStream, reader, writer, |transport| {
                        let mut channel =
                            duplex_provider::Provider::<work_provider::Worker, _>::new(
                                transport,
                                ChannelOptions::default(),
                            );

                        Echo.attach(&mut channel);

                        let channel = channel.listen().unwrap();

                        Ok(async move {
                            channel.close_event().await;

                            Ok::<_, Infallible>(())
                        })
                    });
            },
            TransportOptions::default(),
        )
        .expect("the worker starts");
        let channel = TestWorker::open(owner.transport(), ChannelOptions::default());

        assert_eq!(owner.transport().driver().transport_name(), "stdio");
        assert_eq!(channel.connection(), None);
        assert!(!owner.transport().driver().is_writable());

        let process = owner.start().unwrap();
        let response = channel
            .send_print(&Print {
                text: "in process".into(),
            })
            .expect("the call is sent")
            .await;

        assert_eq!(response.as_deref(), Ok("in process"));

        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        assert_eq!(exit.status, None);
        assert!(!exit.is_kill);
        assert_eq!(process.id(), None);
    });
}

#[test]
fn should_activate_a_client_child_on_a_provider_host() {
    use crate::support::process::protocol::work_provider::{Wait, WorkerChannel};

    LocalRuntime::run(async {
        let owner = PreparedProcess::spawn_thread(
            ProviderStream,
            "child-client",
            |reader, writer| {
                let _ = Worker::new()
                    .set_panic_policy(PanicPolicy::Continue)
                    .serve_stream(ClientStream, reader, writer, |transport| {
                        assert!(!transport.driver().is_writable());

                        let channel = TestWorker::open(transport, ChannelOptions::default());

                        Ok(async move {
                            channel.close_event().await;

                            Ok::<_, Infallible>(())
                        })
                    });
            },
            TransportOptions::default(),
        )
        .unwrap();
        let channel = duplex_provider::Provider::<work_provider::Worker, _>::new(
            owner.transport(),
            ChannelOptions::default(),
        )
        .listen()
        .unwrap();

        assert_eq!(channel.connection(), None);

        let process = owner.start().unwrap();

        tokio::time::timeout(Duration::from_secs(5), async {
            while channel.connection().is_none() {
                assert_eq!(channel.close_reason(), None);
                tokio::task::yield_now().await;
            }

            let mut response = channel.send_wait(&Wait { count: 2 }).unwrap();

            assert_eq!(response.next().await, Some(Ok(1)));
            assert_eq!(response.next().await, Some(Ok(2)));
            assert_eq!(response.next().await, None);
            assert_eq!(response.end().await, Ok(3));
        })
        .await
        .unwrap();

        let exit = process.stop(Duration::from_secs(5)).await.unwrap();

        assert!(!exit.is_kill);
    });
}

#[test]
fn should_release_a_thread_on_abandoned_setup_with_a_retained_channel() {
    use tokio::io::AsyncReadExt;
    use tokio::sync::oneshot;

    LocalRuntime::run(async {
        let (sender, received) = oneshot::channel();
        let owner = PreparedProcess::spawn_thread(
            ClientStream,
            "cancel-setup",
            move |mut input, _output| {
                LocalRuntime::run(async {
                    let mut bytes = Vec::new();

                    input.read_to_end(&mut bytes).await.unwrap();

                    let _ = sender.send(bytes);
                });
            },
            TransportOptions::default(),
        )
        .unwrap();
        let channel = TestWorker::open(owner.transport(), ChannelOptions::default());

        tokio::task::yield_now().await;
        drop(owner);

        let bytes = tokio::time::timeout(Duration::from_secs(5), received)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(bytes, Vec::<u8>::new());
        assert_eq!(
            channel.close_reason(),
            Some(duplex_core::ErrorCode::ClosedChannel)
        );
    });
}

#[test]
fn should_disconnect_retained_channels_when_the_child_finishes() {
    let (reader, _input) = tokio::io::duplex(16);
    let (writer, _output) = tokio::io::duplex(16);
    let mut retained = None;
    let status = Worker::new()
        .set_panic_policy(PanicPolicy::Continue)
        .serve_stream(ClientStream, reader, writer, |transport| {
            retained = Some(TestWorker::open(transport, ChannelOptions::default()));

            Ok(std::future::ready(Ok::<_, Infallible>(())))
        });

    assert_eq!(status, std::process::ExitCode::SUCCESS);
    assert_eq!(
        retained.unwrap().close_reason(),
        Some(duplex_core::ErrorCode::ClosedChannel)
    );
}

#[test]
fn should_revoke_a_channel_when_child_setup_fails() {
    let (reader, _input) = tokio::io::duplex(16);
    let (writer, mut output) = tokio::io::duplex(16);
    let mut retained = None;
    let status = Worker::new()
        .set_panic_policy(PanicPolicy::Continue)
        .serve_stream(ClientStream, reader, writer, |transport| {
            retained = Some(TestWorker::open(transport, ChannelOptions::default()));

            Err::<std::future::Ready<Result<(), &str>>, _>("child setup failed")
        });

    assert_eq!(status, std::process::ExitCode::FAILURE);
    assert_eq!(
        retained.unwrap().close_reason(),
        Some(duplex_core::ErrorCode::ClosedChannel)
    );
    LocalRuntime::run(async {
        use tokio::io::AsyncReadExt;

        assert_eq!(output.read(&mut [0]).await.unwrap(), 0);
    });
}

#[test]
fn should_supervise_a_worker_from_its_parts() {
    LocalRuntime::run(async {
        let mut child = tokio::process::Command::new(TestWorker::path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("the worker starts");
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            panic!("the worker's streams are piped");
        };
        let owner = PreparedProcess::adopt(
            ClientStream,
            child,
            stdout,
            stdin,
            Some(Box::new(stderr) as Box<dyn AsyncRead + Unpin>),
            StderrMode::default(),
            TransportOptions::default(),
        );
        let channel = TestWorker::open(owner.transport(), ChannelOptions::default());

        assert_eq!(owner.transport().driver().transport_name(), "stdio");
        assert_eq!(channel.connection(), None);
        assert!(!owner.transport().driver().is_writable());

        let process = owner.start().unwrap();
        let response = channel
            .send_print(&Print {
                text: "from its parts".into(),
            })
            .expect("the call is sent")
            .await;

        assert_eq!(response.as_deref(), Ok("from its parts"));

        let exit = process
            .stop(Duration::from_secs(5))
            .await
            .expect("the worker stops");

        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
        process.wait_stderr().await;
        assert_eq!(process.stderr_tail(), "from its parts\n");
    });
}
