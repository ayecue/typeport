#[path = "support/lib.rs"]
mod support;

use std::io;
use std::time::Duration;

use support::RuntimeRunner;
use tokio::sync::oneshot;

use crate::{ReadGate, ThreadSetup};

#[test]
fn should_pass_immediately_when_read_gate_open_and_block_until_resume_when_paused() {
    RuntimeRunner::run_local(async {
        let gate = ReadGate::default();

        assert!(!gate.is_paused());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), gate.wait())
                .await
                .is_ok()
        );

        gate.pause();
        assert!(gate.is_paused());
        assert!(
            tokio::time::timeout(Duration::from_millis(10), gate.wait())
                .await
                .is_err()
        );

        let clone = gate.clone();

        clone.pause();
        assert!(gate.is_paused());
        gate.resume();
        assert!(!clone.is_paused());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), gate.wait())
                .await
                .is_ok()
        );
    });
}

#[test]
fn should_wake_waiting_reader_on_resume_notifying_all_waiters() {
    RuntimeRunner::run_local(async {
        let gate = ReadGate::default();

        gate.pause();

        let (tx_one, mut rx_one) = oneshot::channel::<()>();
        let (tx_two, mut rx_two) = oneshot::channel::<()>();
        let first_gate = gate.clone();
        let second_gate = gate.clone();

        tokio::task::spawn_local(async move {
            first_gate.wait().await;

            let _ = tx_one.send(());
        });
        tokio::task::spawn_local(async move {
            second_gate.wait().await;

            let _ = tx_two.send(());
        });

        tokio::task::yield_now().await;
        assert!(rx_one.try_recv().is_err());
        assert!(rx_two.try_recv().is_err());

        gate.resume();
        assert!(
            tokio::time::timeout(Duration::from_secs(1), rx_one)
                .await
                .expect("first waiter wakes")
                .is_ok()
        );
        assert!(
            tokio::time::timeout(Duration::from_secs(1), rx_two)
                .await
                .expect("second waiter wakes")
                .is_ok()
        );
    });
}

#[test]
fn should_report_thread_setup_success_with_thread_name_and_preserve_failure_error() {
    let handle = ThreadSetup::spawn("duplex-tokio-setup-ok", |setup| {
        assert_eq!(std::thread::current().name(), Some("duplex-tokio-setup-ok"));
        setup.succeed();
    })
    .expect("thread setup succeeds");

    assert_eq!(handle.thread().name(), Some("duplex-tokio-setup-ok"));
    handle.join().expect("thread joins cleanly");

    let error = ThreadSetup::spawn("duplex-tokio-setup-fail", |setup| {
        setup.fail(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "denied root",
        ));
    })
    .expect_err("failed setup reports error");

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(error.to_string(), "denied root");
}

#[test]
fn should_report_setup_error_when_body_drops_channel_without_reporting() {
    let error = ThreadSetup::spawn("duplex-tokio-setup-drop", |setup| {
        drop(setup);
    })
    .expect_err("unreported setup is an error");

    assert_eq!(
        error.to_string(),
        "the thread duplex-tokio-setup-drop panicked while it set up its state"
    );
}
