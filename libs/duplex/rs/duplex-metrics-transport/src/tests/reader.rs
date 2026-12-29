use std::cell::Cell;
use std::rc::Rc;

use duplex_core::ErrorCode;
use duplex_transport::{CompletionMode, TransportEnd, TransportFact, TransportObserver};

use super::MetricsReader;
use crate::recorder::Recorder;
use crate::test_support::TestGauges;
use crate::{SampleState, TransportMetrics};

#[test]
fn should_read_live_gauges_and_clear_driver_bytes_only_when_detached() {
    let recorder = Rc::new(Recorder {
        snapshot: Cell::new(TransportMetrics::new(CompletionMode::Tracked, true)),
    });

    recorder.record(TransportFact::DriverBytes(64));
    recorder.record(TransportFact::Received(32));

    let owner = Rc::new(TestGauges::create(11));
    let owner_trait: Rc<dyn duplex_transport::GaugeSource<duplex_transport::TransportGauges>> =
        owner.clone();
    let reader = MetricsReader {
        recorder: Rc::clone(&recorder),
        owner: Rc::downgrade(&owner_trait),
    };

    let live = reader.read();

    assert_eq!(live.state, SampleState::Live);
    assert_eq!(live.gauges, Some(TestGauges::create_gauges(11)));
    assert_eq!(live.driver_bytes_last_observed, Some(64));
    assert_eq!(live.bytes_received, 32);

    drop(owner_trait);
    drop(owner);

    let detached = reader.read();

    assert_eq!(detached.state, SampleState::Detached);
    assert_eq!(detached.gauges, None);
    assert_eq!(detached.driver_bytes_last_observed, None);
    assert_eq!(detached.bytes_received, 32);
}

#[test]
fn should_keep_ending_and_ended_gauges_and_driver_bytes_when_owner_drops() {
    for finish_after_begin in [false, true] {
        let recorder = Rc::new(Recorder {
            snapshot: Cell::new(TransportMetrics::new(CompletionMode::Tracked, true)),
        });
        let end = TransportEnd {
            reason: ErrorCode::ClosedChannel,
            failure: None,
        };

        recorder.record(TransportFact::DriverBytes(48));
        recorder.begin_end(end, TestGauges::create_gauges(19));
        if finish_after_begin {
            recorder.finish();
        }

        let owner = Rc::new(TestGauges::create(99));
        let owner_trait: Rc<dyn duplex_transport::GaugeSource<duplex_transport::TransportGauges>> =
            owner.clone();
        let reader = MetricsReader {
            recorder,
            owner: Rc::downgrade(&owner_trait),
        };

        drop(owner_trait);
        drop(owner);

        let sample = reader.read();

        assert_eq!(
            sample.state,
            if finish_after_begin {
                SampleState::End
            } else {
                SampleState::EndTransition
            }
        );
        assert_eq!(sample.gauges, Some(TestGauges::create_gauges(19)));
        assert_eq!(sample.driver_bytes_last_observed, Some(48));
        assert_eq!(sample.end_details, Some(end));
    }
}
