use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_core::ErrorCode;
use duplex_metrics_channel::{ChannelMetricsExt, ChannelMetricsOptions};
use duplex_metrics_transport::{SampleState, TransportMetricsExt, TransportMetricsOptions};
use duplex_provider::Provider;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::Calculator;
use duplex_transport::{Transport, TransportOptions};

use crate::support::{MeterFixture, Peers, TestDriver};

#[test]
fn should_omit_unavailable_write_counters_and_preserve_distinct_transport_baselines() {
    let sdk = MeterFixture::new();
    let mut metrics = sdk.create_metrics();
    let transport = Transport::prepare(
        TestDriver::default(),
        TransportOptions::new().with_metrics(),
    )
    .start()
    .unwrap();

    transport.downgrade().receive(vec![0]);
    transport.downgrade().receive(vec![0]);
    metrics.add_transport(transport.metrics().unwrap());
    metrics.record();

    let initial = sdk.collect();

    assert!(!initial.counts.contains_key("transport.records_completed"));
    assert!(!initial.counts.contains_key("transport.submission_failures"));
    assert_eq!(initial.counts["transport.invalid_batches"], 2);

    let peers = Peers::new();

    peers.client.downgrade().receive(vec![0]);
    metrics.add_transport(peers.client.metrics().unwrap());
    metrics.record();
    metrics.record();
    assert_eq!(sdk.collect().counts["transport.invalid_batches"], 3);
    transport.downgrade().receive(vec![0]);
    metrics.record();
    assert_eq!(sdk.collect().counts["transport.invalid_batches"], 4);
}

#[test]
fn should_export_transport_counters_and_occupancy_from_active_collectors() {
    let sdk = MeterFixture::new();
    let mut metrics = sdk.create_metrics();
    let peers = Peers::new();
    let reader = peers.client.metrics().unwrap();

    metrics.add_transport(reader.clone());
    metrics.record();

    let initial = sdk.collect();

    assert!(
        !initial
            .gauges
            .contains_key("transport.driver_bytes_last_observed")
    );
    assert_eq!(initial.gauges["transport.attached_channels"], 0);

    let _user = Client::<User, _>::new(&peers.client, ChannelOptions::without_health_checks())
        .connect()
        .unwrap();
    let _provider =
        Provider::<Calculator, _>::new(&peers.provider, ChannelOptions::without_health_checks())
            .listen()
            .unwrap();

    peers.deliver();
    peers.client.downgrade().receive(vec![0]);

    let sample = reader.read();
    let gauges = sample.gauges.unwrap();

    assert!(sample.records_received > 0 && sample.records_submitted > 0);
    assert_eq!(sample.invalid_batches, 1);
    metrics.record();
    metrics.record();

    let result = sdk.collect();

    assert_eq!(result.counts.len(), 11);
    for (name, value) in [
        ("records_received", sample.records_received),
        ("bytes_received", sample.bytes_received),
        ("records_submitted", sample.records_submitted),
        ("bytes_submitted", sample.bytes_submitted),
        ("records_completed", sample.records_completed.unwrap()),
        ("submission_failures", sample.submission_failures.unwrap()),
        ("invalid_batches", sample.invalid_batches),
        ("malformed_slices", sample.malformed_slices),
        ("unrouted_slices", sample.unrouted_slices),
        ("capacity_requests", sample.capacity_requests),
        ("read_pauses", sample.read_pauses),
    ] {
        assert_eq!(result.counts[&format!("transport.{name}")], value, "{name}");
    }

    assert_eq!(result.gauges.len(), 9);
    for (name, value) in [
        ("ordered_bytes", gauges.ordered_bytes.unwrap()),
        ("reserved_bytes", gauges.reserved_bytes),
        ("pending_strategy_bytes", gauges.strategy_bytes.unwrap()),
        (
            "driver_bytes_last_observed",
            sample.driver_bytes_last_observed.unwrap(),
        ),
        ("ready_dispatch_work", gauges.ready_dispatch.unwrap()),
        ("attached_channels", gauges.attached_channels.unwrap()),
        (
            "submitted_record_pending",
            usize::from(gauges.submission_pending),
        ),
        (
            "waiting_for_capacity",
            usize::from(gauges.waiting_for_capacity),
        ),
        ("read_pause_active", usize::from(gauges.reads_paused)),
    ] {
        assert_eq!(
            result.gauges[&format!("transport.{name}")],
            value as u64,
            "{name}"
        );
    }
}

#[test]
fn should_count_pending_submissions_across_live_transports() {
    let sdk = MeterFixture::new();
    let mut metrics = sdk.create_metrics();
    let first = Peers::new();
    let second = Peers::new();
    let _users = [&first, &second].map(|peers| {
        let reader = peers.client.metrics().unwrap();
        let user = Client::<User, _>::new(&peers.client, ChannelOptions::without_health_checks())
            .connect()
            .unwrap();

        while !reader.read().gauges.unwrap().submission_pending {
            assert!(peers.clock.run_task());
        }

        metrics.add_transport(reader);

        user
    });

    metrics.record();
    assert_eq!(
        sdk.collect().gauges["transport.submitted_record_pending"],
        2
    );
    first.client.downgrade().handle_disconnect();
    metrics.record();
    assert_eq!(
        sdk.collect().gauges["transport.submitted_record_pending"],
        1
    );
    second.deliver();
    metrics.record();
    assert_eq!(
        sdk.collect().gauges["transport.submitted_record_pending"],
        0
    );
}

#[test]
fn should_exclude_frozen_transport_and_channel_gauges_during_and_after_close() {
    let sdk = MeterFixture::new();
    let metrics = Rc::new(RefCell::new(sdk.create_metrics()));
    let peers = Peers::new();
    let user = Client::<User, _>::new(
        &peers.client,
        ChannelOptions::without_health_checks().with_metrics(),
    )
    .connect()
    .unwrap();
    let _service =
        Provider::<Calculator, _>::new(&peers.provider, ChannelOptions::without_health_checks())
            .listen()
            .unwrap();
    let transport = peers.client.metrics().unwrap();
    let channel = user.metrics().unwrap();

    metrics.borrow_mut().add_transport(transport.clone());
    metrics.borrow_mut().add_channel(channel.clone());
    peers.deliver();
    metrics.borrow_mut().record();
    assert_eq!(sdk.collect().gauges.len(), 13);
    user.subscribe_close({
        let metrics = Rc::clone(&metrics);
        let transport = transport.clone();

        move |_| {
            assert_eq!(transport.read().state, SampleState::EndTransition);
            assert_eq!(
                channel.read().state,
                duplex_metrics_channel::SampleState::EndTransition
            );
            metrics.borrow_mut().record();
        }
    });
    peers.client.downgrade().handle_disconnect();
    assert!(sdk.collect().gauges.is_empty());
    assert_eq!(transport.read().state, SampleState::End);
    assert!(transport.read().driver_bytes_last_observed.is_some());
    metrics.borrow_mut().record();

    let final_sample = sdk.collect();

    assert!(final_sample.gauges.is_empty());
    assert_eq!(final_sample.counts["channel.sessions_ended:client"], 1);
}

#[test]
fn should_retain_final_deltas_without_retaining_owners_or_stale_gauges() {
    let sdk = MeterFixture::new();
    let mut metrics = sdk.create_metrics();
    let peers = Peers::new();
    let weak = peers.client.downgrade();
    let reader = peers.client.metrics().unwrap();

    metrics.add_transport(reader.clone());
    weak.receive(vec![0]);
    weak.receive(vec![0]);
    metrics.record();
    assert_eq!(sdk.collect().counts["transport.invalid_batches"], 2);

    weak.receive(vec![0]);
    drop(peers);
    assert!(weak.upgrade().is_none());
    assert_eq!(reader.read().state, SampleState::Detached);
    metrics.record();

    let detached = sdk.collect();

    assert_eq!(detached.counts["transport.invalid_batches"], 3);
    assert!(detached.gauges.is_empty());

    let replacement = Peers::new();

    replacement.client.downgrade().receive(vec![0]);
    metrics.add_transport(replacement.client.metrics().unwrap());
    metrics.record();
    assert_eq!(sdk.collect().counts["transport.invalid_batches"], 4);
    drop(metrics);
    assert!(sdk.collect().gauges.is_empty());
}

#[test]
fn should_sum_channels_by_role_and_track_each_reader_through_teardown() {
    let sdk = MeterFixture::new();
    let mut metrics = sdk.create_metrics();
    let options = ChannelOptions::without_health_checks().with_metrics();
    let (client, provider, queue) =
        Memory::create_pair_with_options::<User, Calculator>(options.clone());
    let (second, _service, second_queue) =
        Memory::create_pair_with_options::<User, Calculator>(options);

    metrics.add_channel(client.metrics().unwrap());
    metrics.add_channel(provider.metrics().unwrap());
    metrics.add_channel(second.metrics().unwrap());

    let _first = client.send(&Add { a: 2, b: 3 }).unwrap();
    let _second = second.send(&Add { a: 4, b: 5 }).unwrap();

    metrics.record();

    let handshake = sdk.collect();

    assert_eq!(handshake.gauges["channel.preconnection_messages:client"], 2);
    assert_eq!(handshake.gauges["channel.outbound_requests:client"], 2);
    assert_eq!(handshake.gauges["channel.outbound_requests:provider"], 0);
    assert_eq!(handshake.gauges["channel.inbound_requests:client"], 0);
    assert_eq!(handshake.gauges["channel.waiting_for_credit:client"], 0);
    assert_eq!(handshake.gauges.len(), 8);
    assert_eq!(handshake.counts.len(), 10);
    for role in ["client", "provider"] {
        for name in [
            "sessions_started",
            "sessions_ended",
            "overload_closes",
            "overload_returns",
            "invalid_notifications",
        ] {
            assert_eq!(handshake.counts[&format!("channel.{name}:{role}")], 0);
        }
    }

    queue.deliver();
    metrics.record();
    metrics.record();

    let active = sdk.collect();

    assert_eq!(active.counts["channel.sessions_started:client"], 1);
    assert_eq!(active.counts["channel.sessions_started:provider"], 1);
    assert_eq!(active.gauges["channel.preconnection_messages:client"], 1);
    second_queue.deliver();
    provider.close(ErrorCode::Overload);
    metrics.record();

    let closed = sdk.collect();

    assert_eq!(closed.counts["channel.sessions_started:client"], 2);
    assert_eq!(closed.counts["channel.sessions_ended:provider"], 1);
    assert_eq!(closed.counts["channel.overload_closes:provider"], 1);
    assert_eq!(closed.gauges["channel.preconnection_messages:client"], 0);
    assert!(
        !closed
            .gauges
            .contains_key("channel.waiting_for_credit:provider")
    );
    metrics.record();

    let retired = sdk.collect();

    assert_eq!(closed.counts, retired.counts);
    assert!(
        !retired
            .gauges
            .contains_key("channel.waiting_for_credit:provider")
    );
}
