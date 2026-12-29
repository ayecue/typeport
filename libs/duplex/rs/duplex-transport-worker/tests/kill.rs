use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_test_support::local::LocalRuntime;

use crate::support::process::probe::ProcessProbe;
use crate::support::process::protocol::work_client::{ParentChannel, Spawn};
use crate::support::process::worker::TestWorker;

#[test]
fn should_reap_an_unstarted_child_after_registration_fails() {
    LocalRuntime::run(async {
        let owner = TestWorker::command()
            .prepare(duplex_client_driver_stream::ClientStream)
            .unwrap();
        let id = owner.id().unwrap();
        let channel = TestWorker::open(owner.transport(), ChannelOptions::default());

        owner
            .transport()
            .downgrade()
            .handle_disconnect_with_reason(duplex_core::ErrorCode::Overload);
        assert_eq!(
            owner.start().err(),
            Some(duplex_transport::StartError(
                duplex_core::ErrorCode::Overload
            ))
        );
        assert_eq!(
            channel.close_reason(),
            Some(duplex_core::ErrorCode::Overload)
        );
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_kill_the_worker_when_dropped() {
    LocalRuntime::run(async {
        let process = TestWorker::command()
            .prepare(duplex_client_driver_stream::ClientStream)
            .unwrap()
            .start()
            .unwrap();
        let id = process.id().expect("the worker has a process id");

        assert!(ProcessProbe::is_alive(id));
        drop(process);
        assert!(ProcessProbe::await_end(id, Duration::from_secs(5)).await);
    });
}

#[test]
fn should_kill_the_processes_the_worker_started_with_its_tree() {
    LocalRuntime::run(async {
        let (process, channel) = TestWorker::start(
            TestWorker::command().kill_tree(true),
            ChannelOptions::default(),
        );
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
    LocalRuntime::run(async {
        let (process, channel) = TestWorker::start(
            TestWorker::command().kill_tree(true),
            ChannelOptions::default(),
        );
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
