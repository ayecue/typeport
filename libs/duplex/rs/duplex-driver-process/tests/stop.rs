use std::time::{Duration, Instant};

use duplex_core::ChannelOptions;
use duplex_driver_process::StderrMode;
use duplex_test_support::local::run_local;
use tokio::sync::mpsc;

use crate::support::protocol::work_client::{Block, ParentChannel};
use crate::support::worker::TestWorker;

#[test]
fn should_kill_a_worker_whose_handler_blocks_its_transport_once_the_grace_period_ends() {
    run_local(async {
        let (lines, mut line_receiver) = mpsc::unbounded_channel();
        let process = TestWorker::command()
            .stderr(StderrMode::lines(move |line| {
                let _ = lines.send(line.to_owned());
            }))
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let _channel = TestWorker::open(&process, ChannelOptions::default());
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
    run_local(async {
        let (lines, mut line_receiver) = mpsc::unbounded_channel();
        let process = TestWorker::command()
            .stderr(StderrMode::lines(move |line| {
                let _ = lines.send(line.to_owned());
            }))
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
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
