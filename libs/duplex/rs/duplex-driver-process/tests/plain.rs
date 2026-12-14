use std::sync::{Arc, Mutex};
use std::time::Duration;

use duplex_driver_process::StderrMode;
use duplex_test_support::local::run_local;

use crate::support::plain::TestPlain;
use crate::support::probe::ProcessProbe;

#[test]
fn should_pass_each_output_line_in_order_with_a_null_input_and_the_exit_status() {
    run_local(async {
        let error_lines = Arc::new(Mutex::new(Vec::new()));
        let line_sink = Arc::clone(&error_lines);
        let (process, output) = TestPlain::spawn(TestPlain::create_command("output").stderr(
            StderrMode::lines(move |line| {
                line_sink
                    .lock()
                    .expect("the lines are readable")
                    .push(line.to_owned());
            }),
        ));
        let exit = process.wait().await.expect("the plain process exits");
        let lines = output.read_all(&process).await;

        assert_eq!(lines, ["input ended after 0 bytes", "one", "two", "three"]);
        assert_eq!(
            *error_lines.lock().expect("the lines are readable"),
            ["first error", "second error"]
        );
        assert_eq!(process.stderr_tail(), "first error\nsecond error");
        assert_eq!(exit.status.and_then(|status| status.code()), Some(3));
        assert!(!exit.is_kill, "{exit}");
        assert_eq!(process.exit().map(Result::ok), Some(Some(exit)));
    });
}

#[test]
fn should_kill_the_plain_process_with_its_tree() {
    run_local(async {
        let (process, mut output) =
            TestPlain::spawn(TestPlain::create_command("spawn").kill_tree(true));
        let id = process.id().expect("the plain process has a process id");
        let sleeper_id: u32 = output.next_line().await.parse().expect("a process id");

        assert!(ProcessProbe::is_alive(sleeper_id));

        let exit = process.kill().await.expect("the plain process ends");

        assert!(exit.is_kill, "{exit}");
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
        assert!(ProcessProbe::await_end(sleeper_id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_kill_the_plain_process_and_its_tree_when_dropped() {
    run_local(async {
        let (process, mut output) =
            TestPlain::spawn(TestPlain::create_command("spawn").kill_tree(true));
        let id = process.id().expect("the plain process has a process id");
        let sleeper_id: u32 = output.next_line().await.parse().expect("a process id");

        assert!(ProcessProbe::is_alive(id));
        drop(process);
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
        assert!(ProcessProbe::await_end(sleeper_id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_pass_only_the_variables_it_sets_to_a_plain_process_with_a_cleared_environment() {
    run_local(async {
        let (process, output) = TestPlain::spawn(
            TestPlain::create_command("environment")
                .env_clear()
                .env("GREYBEL_TASK", "7"),
        );
        let exit = process.wait().await.expect("the plain process exits");
        let mut lines: Vec<_> = output
            .read_all(&process)
            .await
            .into_iter()
            .filter(|line| !line.to_uppercase().starts_with("SYSTEMROOT="))
            .collect();

        lines.sort();
        assert!(exit.status.is_some_and(|status| status.success()), "{exit}");
        assert_eq!(lines, ["GREYBEL_TASK=7"]);
    });
}
