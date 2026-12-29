use std::process::{Command, Stdio};

use duplex_provider_driver_stream::ProviderStream;
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, Submission, TransportOptions};
use tokio::time::timeout;
use typecast_stream::OutboundRecord;

use crate::support::pressure::DEADLINE;

#[test]
fn should_reserve_stdout_for_protocol_bytes() {
    // Redirection is process-wide. Run the adapter in a fresh copy of the test executable.
    const CHILD: &str = "DUPLEX_TEST_RESERVED_STDOUT";

    if std::env::var_os(CHILD).is_some() {
        LocalRuntime::run(async {
            let owner = ProviderStream::prepare_reserved_stdio(TransportOptions::new()).unwrap();

            println!("diagnostic");

            let transport = owner.start().unwrap();
            let driver = transport.driver();

            assert_eq!(driver.transport_name(), "stdio");
            assert!(matches!(
                driver.submit(OutboundRecord::from(b"batch".to_vec()), 1),
                Submission::Pending
            ));
            timeout(DEADLINE, async {
                while driver.queued_bytes() > 0 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            assert!(transport.end_reason().is_none());
        });

        return;
    }

    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "stdio::should_reserve_stdout_for_protocol_bytes",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _input = child.stdin.take().unwrap();
    let output = child.wait_with_output().unwrap();
    let diagnostics = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{diagnostics}");
    assert!(diagnostics.contains("diagnostic"));
    assert!(output.stdout.ends_with(b"\x05batch"));
}
