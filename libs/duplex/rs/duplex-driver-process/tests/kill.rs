use std::time::Duration;

use duplex_core::ChannelOptions;
use duplex_test_support::local::run_local;

use crate::support::probe::ProcessProbe;
use crate::support::protocol::work_client::{ParentChannel, Spawn};
use crate::support::worker::TestWorker;

#[test]
fn should_kill_the_worker_when_dropped() {
    run_local(async {
        let process = TestWorker::command().spawn().expect("the worker starts");
        let id = process.id().expect("the worker has a process id");

        assert!(ProcessProbe::is_alive(id));
        drop(process);
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_kill_the_processes_the_worker_started_with_its_tree() {
    run_local(async {
        let process = TestWorker::command()
            .kill_tree(true)
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let id = process.id().expect("the worker has a process id");
        let sleeper_id = channel
            .send_spawn(&Spawn {})
            .expect("the call is sent")
            .await
            .expect("the worker starts a process");

        assert!(ProcessProbe::is_alive(sleeper_id));

        let exit = process.kill().await.expect("the worker ends");

        assert!(exit.is_kill, "{exit}");
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
        assert!(ProcessProbe::await_end(sleeper_id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_kill_the_tree_of_a_dropped_worker() {
    run_local(async {
        let process = TestWorker::command()
            .kill_tree(true)
            .spawn()
            .expect("the worker starts");
        let channel = TestWorker::open(&process, ChannelOptions::default());
        let sleeper_id = channel
            .send_spawn(&Spawn {})
            .expect("the call is sent")
            .await
            .expect("the worker starts a process");

        drop(channel);
        drop(process);
        assert!(ProcessProbe::await_end(sleeper_id, Duration::from_secs(5)).await);
    });
}
