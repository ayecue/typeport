use duplex_transport::CompletionMode;

use crate::{SampleState, TransportMetrics};

#[test]
fn should_initialize_optional_counters_by_completion_mode_and_write_failure_reporting() {
    let default_metrics = TransportMetrics::default();

    assert_eq!(default_metrics.state, SampleState::Live);
    assert!(!default_metrics.saturated);
    assert_eq!(default_metrics.records_completed, None);
    assert_eq!(default_metrics.submission_failures, None);

    for (mode, reports, expected_completed, expected_failures) in [
        (CompletionMode::Untracked, false, None, None),
        (CompletionMode::Untracked, true, None, None),
        (CompletionMode::Tracked, false, Some(0), None),
        (CompletionMode::Tracked, true, Some(0), Some(0)),
    ] {
        let metrics = TransportMetrics::new(mode, reports);

        assert_eq!(metrics.records_completed, expected_completed);
        assert_eq!(metrics.submission_failures, expected_failures);
        assert_eq!(metrics.state, SampleState::Live);
    }
}

#[test]
fn should_count_traffic_and_errors_and_saturate_byte_totals() {
    let mut tracked = TransportMetrics::new(CompletionMode::Tracked, true);

    tracked.receive(0);
    tracked.receive(128);
    tracked.submit(64);
    tracked.submit(32);
    tracked.complete();
    tracked.complete();
    tracked.fail();
    tracked.reject_batch();
    tracked.reject_slice();
    tracked.reject_slice();
    tracked.skip_slice();
    tracked.request_capacity();
    tracked.pause();

    assert_eq!(tracked.records_received, 2);
    assert_eq!(tracked.bytes_received, 128);
    assert_eq!(tracked.records_submitted, 2);
    assert_eq!(tracked.bytes_submitted, 96);
    assert_eq!(tracked.records_completed, Some(2));
    assert_eq!(tracked.submission_failures, Some(1));
    assert_eq!(tracked.invalid_batches, 1);
    assert_eq!(tracked.malformed_slices, 2);
    assert_eq!(tracked.unrouted_slices, 1);
    assert_eq!(tracked.capacity_requests, 1);
    assert_eq!(tracked.read_pauses, 1);
    assert!(!tracked.saturated);

    tracked.bytes_received = u64::MAX - 5;
    tracked.receive(10);
    assert_eq!(tracked.bytes_received, u64::MAX);
    assert!(tracked.saturated);

    let mut untracked = TransportMetrics::new(CompletionMode::Untracked, true);

    untracked.complete();
    untracked.fail();
    assert_eq!(untracked.records_completed, None);
    assert_eq!(untracked.submission_failures, None);
    assert!(!untracked.saturated);

    untracked.records_received = u64::MAX - 1;
    untracked.receive(1);
    untracked.receive(1);
    assert_eq!(untracked.records_received, u64::MAX);
    assert!(untracked.saturated);
}
