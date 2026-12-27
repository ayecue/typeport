use duplex_channel::{ChannelOccupancy, Health};
use duplex_core::Role;
use duplex_transport::{Busy, HandshakeState};

use crate::{ChannelGauges, ChannelMetrics, SampleState};

#[test]
fn should_initialize_metrics_for_the_channel_and_role() {
    for (channel, role) in [(0, Role::Client), (u32::MAX, Role::Provider)] {
        let metrics = ChannelMetrics::new(channel, role);

        assert_eq!(metrics.channel, channel);
        assert_eq!(metrics.role, role);
        assert_eq!(metrics.state, SampleState::Live);
        assert_eq!(metrics.close_reason, None);
        assert_eq!(metrics.gauges, None);
        assert!(!metrics.saturated);
        assert_eq!(metrics.sessions_started, 0);
        assert_eq!(metrics.sessions_ended, 0);
        assert_eq!(metrics.overload_returns, 0);
        assert_eq!(metrics.overload_closes, 0);
        assert_eq!(metrics.invalid_notifications, 0);
    }
}

#[test]
fn should_count_increments_and_propagate_saturation() {
    let mut metrics = ChannelMetrics::new(3, Role::Provider);

    metrics.activate();
    metrics.activate();
    metrics.retire();
    metrics.return_overload();
    metrics.return_overload();
    metrics.return_overload();
    metrics.close_overload();
    metrics.reject_notification();
    metrics.reject_notification();

    assert_eq!(metrics.sessions_started, 2);
    assert_eq!(metrics.sessions_ended, 1);
    assert_eq!(metrics.overload_returns, 3);
    assert_eq!(metrics.overload_closes, 1);
    assert_eq!(metrics.invalid_notifications, 2);
    assert!(!metrics.saturated);

    metrics.sessions_started = u64::MAX - 1;
    metrics.activate();
    assert_eq!(metrics.sessions_started, u64::MAX);
    assert!(metrics.saturated);

    metrics.overload_closes = u64::MAX - 1;
    metrics.close_overload();
    metrics.close_overload();
    assert_eq!(metrics.overload_closes, u64::MAX);
    assert!(metrics.saturated);
}

#[test]
fn should_copy_occupancy_gauges_and_health_including_busy_values() {
    let occupancy = ChannelOccupancy {
        handshake_state: Err(Busy),
        preconnection_messages: Ok(2),
        outbound_requests: Err(Busy),
        inbound_requests: Ok(7),
        awaiting_credit: Some(Err(Busy)),
    };
    let gauges = ChannelGauges::new(occupancy, Health::Unhealthy);

    assert_eq!(gauges.handshake_state, Err(Busy));
    assert_eq!(gauges.health, Health::Unhealthy);
    assert_eq!(gauges.preconnection_messages, Ok(2));
    assert_eq!(gauges.outbound_requests, Err(Busy));
    assert_eq!(gauges.inbound_requests, Ok(7));
    assert_eq!(gauges.awaiting_credit, Some(Err(Busy)));

    let live_occupancy = ChannelOccupancy {
        handshake_state: Ok(HandshakeState::Success),
        preconnection_messages: Ok(0),
        outbound_requests: Ok(1),
        inbound_requests: Ok(0),
        awaiting_credit: None,
    };
    let live_gauges = ChannelGauges::new(live_occupancy, Health::Healthy);

    assert_eq!(live_gauges.handshake_state, Ok(HandshakeState::Success));
    assert_eq!(live_gauges.awaiting_credit, None);
    assert_eq!(live_gauges.health, Health::Healthy);
}
