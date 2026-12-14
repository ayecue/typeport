use std::convert::Infallible;
use std::process::Stdio;
use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, NextMessage, Responder};
use duplex_driver_process::{PanicPolicy, Process, StderrMode, Worker};
use duplex_test_support::local::run_local;
use tokio::io::AsyncRead;

use crate::support::protocol::work_client::{ParentChannel, Print};
use crate::support::protocol::work_provider::{self, WorkerRouter};
use crate::support::worker::TestWorker;

struct Echo;

impl WorkerRouter for Echo {
    fn handle_print(
        &self,
        message: work_provider::Print<'static>,
        responder: Responder<String>,
        _next: NextMessage<work_provider::Print<'static>>,
    ) {
        responder.respond(message.text.into_owned());
    }
}

#[test]
fn should_serve_a_worker_on_a_thread_of_the_process() {
    run_local(async {
        let process = Process::in_process("in-process", |reader, writer| {
            let _ = Worker::new()
                .panic_policy(PanicPolicy::Continue)
                .serve_stream(reader, writer, |transport| async move {
                    let channel = Channel::<work_provider::Worker, _>::new(
                        &transport,
                        ChannelOptions::default(),
                    );

                    Echo.attach(&channel);
                    channel.close_event().await;

                    Ok::<_, Infallible>(())
                });
        })
        .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
fn should_supervise_a_worker_from_its_parts() {
    run_local(async {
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
        let process = Process::from_parts(
            child,
            stdout,
            stdin,
            Some(Box::new(stderr) as Box<dyn AsyncRead + Unpin>),
            StderrMode::default(),
        );
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
