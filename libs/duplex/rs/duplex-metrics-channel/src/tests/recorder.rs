use std::any::Any;
use std::cell::Cell;
use std::rc::Rc;

use duplex_channel::{
    ChannelFact, ChannelObserver, ChannelObserverFactory, ChannelOccupancy, Health,
};
use duplex_core::{ErrorCode, Role};
use duplex_transport::HandshakeState;

use super::{Factory, Recorder};
use crate::{ChannelMetrics, SampleState};

#[test]
fn should_create_independent_recorders_from_the_factory() {
    let factory = Factory;
    let client = factory.create(11, Role::Client);
    let provider = factory.create(12, Role::Provider);

    client.record(ChannelFact::Activated);
    client.record(ChannelFact::OverloadReturned);
    provider.record(ChannelFact::InvalidNotification);

    let client_any: Rc<dyn Any> = client;
    let provider_any: Rc<dyn Any> = provider;
    let client_recorder = client_any
        .downcast::<Recorder>()
        .expect("factory creates Recorder");
    let provider_recorder = provider_any
        .downcast::<Recorder>()
        .expect("factory creates Recorder");

    let client_sample = client_recorder.snapshot.get();

    assert_eq!(client_sample.channel, 11);
    assert_eq!(client_sample.role, Role::Client);
    assert_eq!(client_sample.sessions_started, 1);
    assert_eq!(client_sample.overload_returns, 1);
    assert_eq!(client_sample.invalid_notifications, 0);

    let provider_sample = provider_recorder.snapshot.get();

    assert_eq!(provider_sample.channel, 12);
    assert_eq!(provider_sample.role, Role::Provider);
    assert_eq!(provider_sample.sessions_started, 0);
    assert_eq!(provider_sample.invalid_notifications, 1);
}

#[test]
fn should_track_lifecycle_counters_and_reset_health_on_retire() {
    let recorder = Recorder {
        snapshot: Cell::new(ChannelMetrics::new(7, Role::Client)),
        health: Cell::new(Health::Healthy),
    };

    recorder.record(ChannelFact::HealthPublished(Health::Unhealthy));
    assert_eq!(recorder.health.get(), Health::Unhealthy);
    recorder.record(ChannelFact::Activated);
    recorder.record(ChannelFact::Activated);
    recorder.record(ChannelFact::Retired);
    recorder.record(ChannelFact::OverloadReturned);
    recorder.record(ChannelFact::OverloadClosed);
    recorder.record(ChannelFact::InvalidNotification);

    assert_eq!(recorder.health.get(), Health::Healthy);

    let sample = recorder.snapshot.get();

    assert_eq!(sample.sessions_started, 2);
    assert_eq!(sample.sessions_ended, 1);
    assert_eq!(sample.overload_returns, 1);
    assert_eq!(sample.overload_closes, 1);
    assert_eq!(sample.invalid_notifications, 1);
    assert_eq!(sample.state, SampleState::Live);
}

#[test]
fn should_freeze_gauges_at_begin_end_and_ignore_facts_after_finish() {
    let recorder = Recorder {
        snapshot: Cell::new(ChannelMetrics::new(9, Role::Provider)),
        health: Cell::new(Health::Healthy),
    };
    let occupancy = ChannelOccupancy {
        handshake_state: Ok(HandshakeState::InFlight),
        preconnection_messages: Ok(3),
        outbound_requests: Ok(1),
        inbound_requests: Ok(2),
        awaiting_credit: Some(Ok(4)),
    };

    recorder.record(ChannelFact::HealthPublished(Health::Unhealthy));
    recorder.begin_end(ErrorCode::Overload, occupancy);

    let ending = recorder.snapshot.get();

    assert_eq!(ending.state, SampleState::EndTransition);
    assert_eq!(ending.close_reason, Some(ErrorCode::Overload));

    let gauges = ending.gauges.expect("gauges captured at begin_end");

    assert_eq!(gauges.health, Health::Unhealthy);
    assert_eq!(gauges.handshake_state, Ok(HandshakeState::InFlight));
    assert_eq!(gauges.awaiting_credit, Some(Ok(4)));
    assert_eq!(gauges.outbound_requests, Ok(1));

    recorder.record(ChannelFact::Activated);

    let after_end_entry = recorder.snapshot.get();

    assert_eq!(after_end_entry.sessions_started, 1);
    assert_eq!(after_end_entry.state, SampleState::EndTransition);
    assert_eq!(after_end_entry.gauges, ending.gauges);

    recorder.finish();
    assert_eq!(recorder.snapshot.get().state, SampleState::End);
    recorder.record(ChannelFact::Activated);

    let ended = recorder.snapshot.get();

    assert_eq!(ended.state, SampleState::End);
    assert_eq!(ended.sessions_started, 1);
    assert_eq!(ended.close_reason, Some(ErrorCode::Overload));
    assert_eq!(ended.gauges, ending.gauges);
}
