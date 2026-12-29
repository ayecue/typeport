use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_transport::{
    CompletionMode, TransportEnd, TransportFact, TransportObserver, TransportObserverFactory,
};

use super::{Factory, Recorder};
use crate::test_support::TestGauges;
use crate::{SampleState, TransportMetrics};

#[test]
fn should_create_recorders_matching_factory_completion_and_failure_flags() {
    let factory = Factory;
    let tracked = factory.create(CompletionMode::Tracked, false);
    let untracked = factory.create(CompletionMode::Untracked, true);

    tracked.record(TransportFact::Submitted(16));
    untracked.record(TransportFact::Received(24));

    let tracked_any: Rc<dyn Any> = tracked;
    let untracked_any: Rc<dyn Any> = untracked;
    let tracked_recorder = tracked_any
        .downcast::<Recorder>()
        .expect("factory creates Recorder");
    let untracked_recorder = untracked_any
        .downcast::<Recorder>()
        .expect("factory creates Recorder");

    let tracked_sample = tracked_recorder.snapshot.get();

    assert_eq!(tracked_sample.records_completed, Some(0));
    assert_eq!(tracked_sample.submission_failures, None);
    assert_eq!(tracked_sample.records_submitted, 1);
    assert_eq!(tracked_sample.bytes_submitted, 16);
    assert_eq!(tracked_sample.bytes_received, 0);

    let untracked_sample = untracked_recorder.snapshot.get();

    assert_eq!(untracked_sample.records_completed, None);
    assert_eq!(untracked_sample.submission_failures, None);
    assert_eq!(untracked_sample.records_received, 1);
    assert_eq!(untracked_sample.bytes_received, 24);
}

#[test]
fn should_apply_every_transport_fact_and_gate_optional_counters() {
    let recorder = Recorder {
        snapshot: Cell::new(TransportMetrics::new(CompletionMode::Tracked, true)),
    };

    recorder.record(TransportFact::Received(128));
    recorder.record(TransportFact::Submitted(64));
    recorder.record(TransportFact::Completed);
    recorder.record(TransportFact::WriteFailure);
    recorder.record(TransportFact::InvalidBatch);
    recorder.record(TransportFact::MalformedSlice);
    recorder.record(TransportFact::UnroutedSlice);
    recorder.record(TransportFact::CapacityRequested);
    recorder.record(TransportFact::ReadPause);
    recorder.record(TransportFact::DriverBytes(512));
    recorder.record(TransportFact::DriverBytes(256));

    let sample = recorder.snapshot.get();

    assert_eq!(sample.records_received, 1);
    assert_eq!(sample.bytes_received, 128);
    assert_eq!(sample.records_submitted, 1);
    assert_eq!(sample.bytes_submitted, 64);
    assert_eq!(sample.records_completed, Some(1));
    assert_eq!(sample.submission_failures, Some(1));
    assert_eq!(sample.invalid_batches, 1);
    assert_eq!(sample.malformed_slices, 1);
    assert_eq!(sample.unrouted_slices, 1);
    assert_eq!(sample.capacity_requests, 1);
    assert_eq!(sample.read_pauses, 1);
    assert_eq!(sample.driver_bytes_last_observed, Some(256));

    let untracked = Recorder {
        snapshot: Cell::new(TransportMetrics::new(CompletionMode::Untracked, false)),
    };

    untracked.record(TransportFact::Completed);
    untracked.record(TransportFact::WriteFailure);
    assert_eq!(untracked.snapshot.get().records_completed, None);
    assert_eq!(untracked.snapshot.get().submission_failures, None);
}

#[test]
fn should_freeze_end_gauges_and_ignore_facts_after_finish() {
    let recorder = Recorder {
        snapshot: Cell::new(TransportMetrics::new(CompletionMode::Tracked, true)),
    };
    let end = TransportEnd {
        reason: ErrorCode::ConnectionLoss,
        failure: None,
    };
    let gauges = TestGauges::create_gauges(77);

    recorder.record(TransportFact::Received(10));
    recorder.record(TransportFact::DriverBytes(64));
    recorder.begin_end(end, gauges);
    recorder.record(TransportFact::Received(5));

    let ending = recorder.snapshot.get();

    assert_eq!(ending.state, SampleState::EndTransition);
    assert_eq!(ending.end_details, Some(end));
    assert_eq!(ending.gauges, Some(gauges));
    assert_eq!(ending.records_received, 2);
    assert_eq!(ending.bytes_received, 15);
    assert_eq!(ending.driver_bytes_last_observed, Some(64));

    recorder.finish();
    recorder.record(TransportFact::Received(100));
    recorder.record(TransportFact::DriverBytes(999));

    let finished = recorder.snapshot.get();

    assert_eq!(finished.state, SampleState::End);
    assert_eq!(finished.bytes_received, 15);
    assert_eq!(finished.driver_bytes_last_observed, Some(64));
    assert_eq!(finished.end_details, Some(end));
    assert_eq!(finished.gauges, Some(gauges));
}
