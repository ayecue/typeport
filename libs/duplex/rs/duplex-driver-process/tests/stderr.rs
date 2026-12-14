use std::sync::{Arc, Mutex};

use duplex_core::ChannelOptions;
use duplex_driver_process::StderrMode;
use duplex_test_support::local::run_local;

use crate::support::protocol::work_client::{ParentChannel, Stderr};
use crate::support::worker::TestWorker;

#[test]
fn should_keep_the_last_bytes_of_standard_error_from_a_character_boundary() {
    const TEXT: &str = "äöü € 🦀 ";
    const COUNT: u32 = 1000;

    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let _call = channel
            .send_stderr(&Stderr {
                text: TEXT.into(),
                count: COUNT,
            })
            .expect("the call is sent")
            .await;

        process.wait().await.expect("the worker exits");
        process.wait_stderr().await;

        let output = TEXT.repeat(COUNT as usize);
        let tail = process.stderr_tail();

        assert!(output.len() > 10 * 1024);
        assert!(tail.len() <= StderrMode::DEFAULT_TAIL, "{}", tail.len());
        assert!(tail.len() > StderrMode::DEFAULT_TAIL - 4, "{}", tail.len());
        assert!(output.ends_with(&tail), "{tail}");
    });
}

#[test]
fn should_pass_each_line_of_standard_error_in_order() {
    run_local(async {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let process = TestWorker::command()
            .stderr(StderrMode::lines({
                let lines = Arc::clone(&lines);

                move |line| {
                    lines
                        .lock()
                        .expect("the lines are readable")
                        .push(line.to_owned());
                }
            }))
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let _call = channel
            .send_stderr(&Stderr {
                text: "zeile ä\r\n".into(),
                count: 100,
            })
            .expect("the call is sent")
            .await;

        process.wait().await.expect("the worker exits");
        process.wait_stderr().await;

        assert_eq!(
            *lines.lock().expect("the lines are readable"),
            vec!["zeile ä"; 100]
        );
        assert!(process.stderr_tail().ends_with("zeile ä\r\n"));
    });
}
