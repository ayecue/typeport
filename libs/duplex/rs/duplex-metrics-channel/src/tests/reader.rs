use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::{ChannelFact, ChannelObserver, ChannelOccupancy, Health};
use duplex_core::{ErrorCode, Role};
use duplex_transport::GaugeSource;

use super::ChannelMetricsReader;
use crate::recorder::Recorder;
use crate::test_support::{TestChannel, TestGauges};
use crate::{ChannelMetrics, ChannelMetricsExt, SampleState};

#[test]
fn should_read_live_gauges_with_normal_and_detailed_scans() {
    let recorder = Rc::new(Recorder {
        snapshot: Cell::new(ChannelMetrics::new(3, Role::Client)),
        health: Cell::new(Health::Unhealthy),
    });

    recorder.record(ChannelFact::Activated);

    let owner = Rc::new(TestGauges::create(TestGauges::occupancy(5)));
    let owner_trait: Rc<dyn GaugeSource<ChannelOccupancy>> = owner.clone();
    let reader = ChannelMetricsReader {
        recorder,
        owner: Rc::downgrade(&owner_trait),
    };

    let normal = reader.read();

    assert_eq!(normal.state, SampleState::Live);
    assert_eq!(normal.sessions_started, 1);
    assert_eq!(
        normal
            .gauges
            .map(|gauges| (gauges.inbound_requests, gauges.health)),
        Some((Ok(5), Health::Unhealthy))
    );
    assert_eq!(owner.calls(), vec![false]);

    let detailed = reader.read_detailed();

    assert_eq!(detailed.state, SampleState::Live);
    assert_eq!(owner.calls(), vec![false, true]);
}

#[test]
fn should_report_detached_when_owner_drops_and_freeze_ending_and_ended_samples() {
    let recorder = Rc::new(Recorder {
        snapshot: Cell::new(ChannelMetrics::new(4, Role::Provider)),
        health: Cell::new(Health::Healthy),
    });
    let owner = Rc::new(TestGauges::create(TestGauges::occupancy(2)));
    let owner_trait: Rc<dyn GaugeSource<ChannelOccupancy>> = owner.clone();
    let weak_owner = Rc::downgrade(&owner_trait);
    let reader = ChannelMetricsReader {
        recorder: Rc::clone(&recorder),
        owner: weak_owner,
    };

    drop(owner_trait);
    drop(owner);

    let detached = reader.read();

    assert_eq!(detached.state, SampleState::Detached);
    assert_eq!(detached.gauges, None);

    let live_owner = Rc::new(TestGauges::create(TestGauges::occupancy(8)));
    let live_owner_trait: Rc<dyn GaugeSource<ChannelOccupancy>> = live_owner.clone();
    let ending_reader = ChannelMetricsReader {
        recorder: Rc::clone(&recorder),
        owner: Rc::downgrade(&live_owner_trait),
    };

    recorder.begin_end(ErrorCode::ClosedChannel, TestGauges::occupancy(8));
    recorder.finish();

    let frozen_ended = ending_reader.read();

    assert_eq!(frozen_ended.state, SampleState::End);
    assert_eq!(frozen_ended.close_reason, Some(ErrorCode::ClosedChannel));
    assert_eq!(
        frozen_ended.gauges.map(|gauges| gauges.inbound_requests),
        Some(Ok(8))
    );
    assert_eq!(live_owner.calls(), Vec::<bool>::new());

    let ending_only = Rc::new(Recorder {
        snapshot: Cell::new(ChannelMetrics::new(4, Role::Provider)),
        health: Cell::new(Health::Healthy),
    });

    ending_only.begin_end(ErrorCode::Overload, TestGauges::occupancy(6));

    let ending_gauges_reader = ChannelMetricsReader {
        recorder: ending_only,
        owner: Rc::downgrade(&live_owner_trait),
    };

    assert_eq!(
        ending_gauges_reader.read().state,
        SampleState::EndTransition
    );
    drop(live_owner_trait);
    drop(live_owner);

    let ending_after_drop = ending_gauges_reader.read();

    assert_eq!(ending_after_drop.state, SampleState::EndTransition);
    assert_eq!(
        ending_after_drop
            .gauges
            .map(|gauges| gauges.inbound_requests),
        Some(Ok(6))
    );
}

#[test]
fn should_resolve_metrics_only_for_matching_recorders_and_observations() {
    let recorder = Rc::new(Recorder {
        snapshot: Cell::new(ChannelMetrics::new(5, Role::Client)),
        health: Cell::new(Health::Healthy),
    });

    recorder.record(ChannelFact::Activated);

    let owner = Rc::new(TestGauges::create(TestGauges::occupancy(3)));
    let owner_trait: Rc<dyn GaugeSource<ChannelOccupancy>> = owner.clone();
    let weak_owner = Rc::downgrade(&owner_trait);

    let absent = TestChannel::create(
        Rc::clone(&recorder) as Rc<dyn Any>,
        weak_owner.clone(),
        false,
    );

    assert!(absent.metrics().is_none());

    let wrong_recorder = TestChannel::create(Rc::new(42_u32), weak_owner.clone(), true);

    assert!(wrong_recorder.metrics().is_none());

    let channel = TestChannel::create(Rc::clone(&recorder) as Rc<dyn Any>, weak_owner, true);
    let metrics = channel.metrics().expect("matching metrics observer").read();

    assert_eq!(metrics.channel, 5);
    assert_eq!(metrics.sessions_started, 1);
    assert_eq!(
        metrics.gauges.map(|gauges| gauges.inbound_requests),
        Some(Ok(3))
    );
}
