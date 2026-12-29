#[path = "support/state.rs"]
mod support;

use std::rc::Rc;
use std::task::Poll;

use duplex_core::{ErrorCode, Role};
use duplex_transport::frame::CORE_MAJOR;
use duplex_transport::{Driver, Error, FailureCategory, Submission, TransportEnd};
use support::{PortPair, StubSink, WireEvent};

use super::PortState;

#[test]
fn should_disconnect_peer_immediately_when_receive_ends_transport_while_alive() {
    let pair = PortPair::create();
    let alias = pair.local.clone();
    let local_log = pair.local.driver().log().sent();

    assert_eq!(local_log, Vec::<WireEvent>::new());

    let (mut peer_relay, peer_port) = PortPair::spawn_relay(&pair.peer, 1, Role::Client);
    let (mut peer_sender, _peer_receiver) = peer_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    pair.local.driver().set_on_receive(|transport, _bytes| {
        transport.downgrade().handle_disconnect();
    });

    assert!(matches!(
        PortPair::poll_now(peer_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut peer_relay);

    pair.scheduler.run_deferred();
    assert!(!pair.peer.driver().is_writable());
    assert!(matches!(PortPair::poll_drain(&pair.peer), Poll::Pending));

    pair.pump();

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.local.driver().log().ack_count(), 0);
    assert_eq!(
        pair.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );
    assert!(!pair.local.driver().log().listeners_attached());
    assert_eq!(pair.peer.driver().queued_bytes(), 0);
    assert!(pair.peer.driver().is_writable());
    assert_eq!(
        PortPair::poll_drain(&pair.peer),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );

    let local_log_handle = pair.local.driver().log_handle();

    drop(pair.local);
    drop(alias);
    assert_eq!(
        local_log_handle.disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );
    assert_eq!(local_log_handle.detach_count(), 1);
}

#[test]
fn should_disconnect_peer_immediately_on_external_teardown_while_paused_without_resume() {
    let pair = PortPair::create();
    let alias = pair.local.clone();
    let local_log = pair.local.driver().log_handle();
    let (mut peer_relay, peer_port) = PortPair::spawn_relay(&pair.peer, 1, Role::Client);
    let (mut peer_sender, _) = peer_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    pair.local.driver().pause();
    assert!(matches!(
        PortPair::poll_now(peer_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut peer_relay);

    pair.scheduler.run_deferred();
    assert!(!pair.peer.driver().is_writable());
    assert!(pair.peer.driver().queued_bytes() > 0);

    // Local receives the batch while paused, withholding BATCH_RECEIVED.
    assert!(pair.local.driver().deliver_next());
    assert_eq!(local_log.ack_count(), 0);
    assert_eq!(local_log.disconnects(), Vec::new());

    // External teardown while Transport + alias stay alive and resume() is never called.
    pair.local
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::Overload);

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::Overload));
    assert_eq!(local_log.ack_count(), 0);
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert!(!local_log.listeners_attached());
    assert_eq!(local_log.detach_count(), 1);

    pair.pump();

    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.peer.driver().queued_bytes(), 0);
    assert!(pair.peer.driver().is_writable());
    assert_eq!(
        PortPair::poll_drain(&pair.peer),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );

    // Late resume() and drops produce neither ack nor duplicate disconnect.
    pair.local.driver().resume();
    drop(alias);
    drop(pair.local);
    assert_eq!(local_log.ack_count(), 0);
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(local_log.detach_count(), 1);
}

#[test]
fn should_disconnect_peer_immediately_on_external_teardown_while_idle() {
    let pair = PortPair::create();
    let alias = pair.local.clone();
    let local_log = pair.local.driver().log_handle();

    pair.local
        .downgrade()
        .handle_disconnect_with_reason(ErrorCode::Overload);

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::Overload));
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert!(!local_log.listeners_attached());
    assert_eq!(local_log.detach_count(), 1);

    pair.pump();
    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));

    drop(alias);
    drop(pair.local);
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(local_log.detach_count(), 1);
}

#[test]
fn should_attribute_explicit_synchronous_transfer_error_and_clear_pending_bytes() {
    let pair = PortPair::create();
    let local_log = pair.local.driver().log_handle();
    let (mut local_relay, local_port) = PortPair::spawn_relay(&pair.local, 1, Role::Client);
    let (mut local_sender, _) = local_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    pair.local.driver().fail_submits();
    assert!(matches!(
        PortPair::poll_now(local_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut local_relay);

    pair.scheduler.run_deferred();

    assert_eq!(
        pair.local.end_details(),
        Some(TransportEnd {
            reason: ErrorCode::ConnectionLoss,
            failure: Some(FailureCategory::Write),
        })
    );
    assert_eq!(pair.local.driver().queued_bytes(), 0);
    assert!(pair.local.driver().is_writable());
    assert!(!local_log.listeners_attached());
    assert_eq!(local_log.detach_count(), 1);
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    pair.pump();
    assert_eq!(
        pair.peer.end_details(),
        Some(TransportEnd {
            reason: ErrorCode::ConnectionLoss,
            failure: None,
        })
    );
    assert_eq!(pair.peer.driver().log().disconnects(), Vec::new());

    pair.local
        .driver()
        .state()
        .handle_batch_receival(pair.local.driver());
    drop(pair.local);
    assert_eq!(local_log.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(local_log.detach_count(), 1);
}

#[test]
fn should_end_pending_peer_write_when_posting_a_deferred_ack_fails() {
    let pair = PortPair::create();
    let (mut relay, port) = PortPair::spawn_relay(&pair.peer, 1, Role::Client);
    let (mut sender, _receiver) = port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);
    let local = pair.local.driver();
    let peer = pair.peer.driver();

    local.set_on_receive(|transport, _| transport.driver().pause());
    local.fail_acks();
    assert_eq!(PortPair::poll_now(sender.send(&batch)), Poll::Ready(Ok(())));

    let _ = PortPair::poll_relay(&mut relay);

    pair.pump();
    assert!(peer.queued_bytes() > 0);
    assert!(PortPair::poll_drain(&pair.peer).is_pending());
    assert_eq!(local.log().sent(), Vec::new());

    local.resume();
    pair.pump();

    let end = TransportEnd {
        reason: ErrorCode::ConnectionLoss,
        failure: None,
    };

    assert_eq!(pair.local.end_details(), Some(end));
    assert_eq!(pair.peer.end_details(), Some(end));
    assert_eq!(peer.queued_bytes(), 0);
    assert!(peer.is_writable());
    assert_eq!(
        PortPair::poll_drain(&pair.peer),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
    peer.state().handle_batch_receival(peer);
    local.resume();
    local.handle_end();
    assert_eq!(
        local.log().sent(),
        vec![WireEvent::Disconnect(ErrorCode::ConnectionLoss)]
    );
    assert_eq!(peer.log().disconnects(), Vec::new());
    assert_eq!(local.log().detach_count(), 1);
    assert_eq!(peer.log().detach_count(), 1);
}

#[test]
fn should_complete_once_for_receipts_during_post() {
    let state = PortState::default();
    let sink = StubSink::default();
    let result = state.submit(8, 1, &sink, || {
        state.handle_batch_receival(&sink);
        state.handle_batch_receival(&sink);
        assert!(!state.is_writable());
        assert!(matches!(
            state.submit(8, 2, &sink, || panic!("overlapping post")),
            Submission::Failure(ErrorCode::ConnectionLoss)
        ));

        true
    });

    assert!(matches!(result, Submission::Complete));
    assert!(state.is_writable());
    assert_eq!(state.queued_bytes(), 0);
    state.handle_batch_receival(&sink);
    assert_eq!(sink.completed(), Vec::<u64>::new());
    assert!(matches!(
        state.submit(8, 2, &sink, || true),
        Submission::Pending
    ));
    state.handle_batch_receival(&sink);
    assert_eq!(sink.completed(), vec![2]);
}

#[test]
fn should_report_a_post_failure_after_a_synchronous_receipt() {
    let state = PortState::default();
    let sink = StubSink::default();
    let result = state.submit(8, 1, &sink, || {
        state.handle_batch_receival(&sink);

        false
    });

    assert!(matches!(
        result,
        Submission::Failure(ErrorCode::ConnectionLoss)
    ));
    assert_eq!(sink.failed_writes(), vec![(1, FailureCategory::Write)]);
    assert_eq!(sink.completed(), Vec::<u64>::new());
    assert_eq!(state.queued_bytes(), 0);
}

#[test]
fn should_preserve_peer_shutdown_during_post() {
    for (acknowledged, posted) in [(false, false), (true, false), (true, true)] {
        let state = PortState::default();
        let sink = StubSink::default();

        let result = state.submit(8, 1, &sink, || {
            if acknowledged {
                state.handle_batch_receival(&sink);
            }

            state.handle_peer_disconnect(&sink, ErrorCode::Panic);

            posted
        });

        assert!(matches!(
            result,
            Submission::Failure(ErrorCode::ConnectionLoss)
        ));
        assert_eq!(sink.end_reason(), Some(ErrorCode::Panic));
        assert_eq!(sink.completed(), Vec::<u64>::new());
        assert_eq!(sink.failed_writes(), Vec::new());
        assert_eq!(sink.disconnects(), Vec::new());
        assert_eq!(sink.detach_count(), 1);
    }
}

#[test]
fn should_not_fabricate_write_failure_on_peer_disconnect_and_clear_pending_bytes() {
    let pair = PortPair::create();
    let local_log = pair.local.driver().log_handle();
    let (mut local_relay, local_port) = PortPair::spawn_relay(&pair.local, 1, Role::Client);
    let (mut local_sender, _) = local_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    assert!(matches!(
        PortPair::poll_now(local_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut local_relay);

    pair.scheduler.run_deferred();
    assert!(!pair.local.driver().is_writable());
    assert!(pair.local.driver().queued_bytes() > 0);

    // Peer sends PORT_DISCONNECTED while local has a pending tracked write.
    pair.local
        .driver()
        .state()
        .handle_peer_disconnect(pair.local.driver(), ErrorCode::Panic);

    assert_eq!(
        pair.local.end_details(),
        Some(TransportEnd {
            reason: ErrorCode::Panic,
            failure: None,
        })
    );
    assert_eq!(pair.local.driver().queued_bytes(), 0);
    assert!(pair.local.driver().is_writable());
    assert!(!local_log.listeners_attached());
    assert_eq!(local_log.detach_count(), 1);
    assert_eq!(local_log.disconnects(), Vec::new());

    // Late ack and drop do nothing.
    pair.local
        .driver()
        .state()
        .handle_batch_receival(pair.local.driver());
    drop(pair.local);
    assert_eq!(local_log.disconnects(), Vec::new());
}

#[test]
fn should_preserve_true_pending_state_for_zero_byte_submission_and_reject_overlap() {
    let state = PortState::default();
    let sink = StubSink::default();

    assert!(state.is_writable());
    assert!(matches!(
        state.submit(0, 1, &sink, || true),
        Submission::Pending
    ));
    assert_eq!(state.queued_bytes(), 0);
    assert!(!state.is_writable());

    assert!(matches!(
        state.submit(4, 2, &sink, || true),
        Submission::Failure(ErrorCode::ConnectionLoss)
    ));
    assert_eq!(sink.failed_writes(), Vec::new());
    assert!(!state.is_writable());

    state.handle_batch_receival(&sink);
    assert!(state.is_writable());
    assert_eq!(sink.completed(), vec![1]);
}

#[test]
fn should_disconnect_without_ack_when_paused_relay_tears_down() {
    let pair = PortPair::create();
    let alias = pair.local.clone();
    let (mut peer_relay, peer_port) = PortPair::spawn_relay(&pair.peer, 1, Role::Client);
    let (_local_relay, local_port) = PortPair::spawn_relay(&pair.local, 1, Role::Provider);
    let (mut peer_sender, _peer_receiver) = peer_port.split();
    let (_local_sender, mut local_receiver) = local_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    assert!(matches!(
        PortPair::poll_now(peer_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut peer_relay);

    pair.scheduler.run_deferred();
    assert!(!pair.peer.driver().is_writable());

    assert!(pair.local.driver().deliver_next());
    assert_eq!(pair.local.driver().log().ack_count(), 0);
    assert_eq!(pair.local.driver().log().disconnects(), Vec::new());

    pair.local.downgrade().handle_disconnect();

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.local.driver().log().ack_count(), 0);
    assert_eq!(
        pair.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );
    assert!(!pair.local.driver().log().listeners_attached());
    assert_eq!(pair.local.driver().log().detach_count(), 1);

    pair.pump();

    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(
        PortPair::poll_drain(&pair.peer),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
    assert!(matches!(
        PortPair::poll_now(local_receiver.take_pending()),
        Poll::Ready(Some(_))
    ));

    drop(alias);
    drop(pair.local);
}

#[test]
fn should_withhold_ack_during_synchronous_pause_and_resume_inside_receive() {
    let state = PortState::default();
    let sink = StubSink::default();

    state.handle_batch(&sink, || {
        state.pause();
        state.resume(&sink);
        assert_eq!(sink.ack_count(), 0);
    });

    assert_eq!(sink.ack_count(), 1);
    assert_eq!(sink.disconnects(), Vec::new());

    // Teardown after an in-receive pause/resume must emit disconnect only, never a premature ack.
    let teardown_state = PortState::default();
    let teardown_sink = StubSink::default();

    teardown_state.handle_batch(&teardown_sink, || {
        teardown_state.pause();
        teardown_state.resume(&teardown_sink);
        assert_eq!(teardown_sink.ack_count(), 0);
        teardown_state.handle_end(&teardown_sink);
    });

    assert_eq!(teardown_sink.ack_count(), 0);
    assert_eq!(teardown_sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(teardown_sink.detach_count(), 1);

    teardown_state.disconnect(&teardown_sink, true);
    assert_eq!(teardown_sink.disconnects().len(), 1);
    assert_eq!(teardown_sink.detach_count(), 1);
}

#[test]
fn should_acknowledge_paused_batch_once_on_healthy_resume() {
    let state = PortState::default();
    let sink = StubSink::default();

    state.handle_batch(&sink, || state.pause());
    assert_eq!(sink.ack_count(), 0);

    state.resume(&sink);
    assert_eq!(sink.ack_count(), 1);
    assert_eq!(sink.disconnects(), Vec::new());

    state.resume(&sink);
    assert_eq!(sink.ack_count(), 1);
}

#[test]
fn should_disconnect_instead_of_acking_when_paused_transport_ends_before_resume() {
    let state = PortState::default();
    let sink = StubSink::default();

    state.handle_batch(&sink, || state.pause());
    assert_eq!(sink.ack_count(), 0);

    state.handle_end(&sink);
    state.resume(&sink);

    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.detach_count(), 1);

    state.resume(&sink);
    state.disconnect(&sink, true);
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects().len(), 1);
    assert_eq!(sink.detach_count(), 1);
}

#[test]
fn should_disconnect_without_processing_or_acking_duplicate_unacknowledged_batch() {
    let pair = PortPair::create();
    let (_local_relay, local_port) = PortPair::spawn_relay(&pair.local, 1, Role::Provider);
    let (_local_sender, mut local_receiver) = local_port.split();
    let first = PortPair::encode_ping_batch(1, 1, None);
    let second_with_alias = PortPair::encode_ping_batch(1, 2, Some(1));

    pair.local
        .driver()
        .state()
        .handle_batch(pair.local.driver(), || {
            pair.local.downgrade().receive(first);
        });
    assert_eq!(pair.local.driver().log().ack_count(), 0);
    assert_eq!(pair.local.driver().log().disconnects(), Vec::new());

    let mut second_received = false;

    pair.local
        .driver()
        .state()
        .handle_batch(pair.local.driver(), || {
            second_received = true;
            pair.local.downgrade().receive(second_with_alias);
        });

    assert!(!second_received);
    assert_eq!(pair.local.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.local.driver().log().ack_count(), 0);
    assert_eq!(
        pair.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );
    assert!(!pair.local.driver().log().listeners_attached());
    assert_eq!(pair.local.driver().log().detach_count(), 1);

    let Poll::Ready(Some(first_pending)) = PortPair::poll_now(local_receiver.take_pending()) else {
        panic!("expected first relayed batch");
    };

    assert_eq!(first_pending.bytes()[8..12], 1u32.to_le_bytes());
    first_pending.acknowledge();

    if let Poll::Ready(Some(batch)) = PortPair::poll_now(local_receiver.take_pending()) {
        assert_ne!(batch.bytes()[8..12], 2u32.to_le_bytes());
        batch.acknowledge();
    }

    assert!(matches!(
        PortPair::poll_now(local_receiver.take_pending()),
        Poll::Ready(None)
    ));
}

#[test]
fn should_reject_reentrant_batch_during_receive_without_processing_or_acking() {
    let state = Rc::new(PortState::default());
    let sink = Rc::new(StubSink::default());
    let mut nested_received = false;

    state.handle_batch(sink.as_ref(), || {
        state.handle_batch(sink.as_ref(), || {
            nested_received = true;
        });
    });

    assert!(!nested_received);
    assert_eq!(sink.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.detach_count(), 1);
}

#[test]
fn should_disconnect_when_complete_write_callback_ends_transport_even_with_paused_ack() {
    let state = Rc::new(PortState::default());
    let sink = Rc::new(StubSink::default());

    state.handle_batch(sink.as_ref(), || state.pause());
    assert_eq!(sink.ack_count(), 0);
    assert!(matches!(
        state.submit(12, 7, sink.as_ref(), || true),
        Submission::Pending
    ));
    assert!(!state.is_writable());
    assert_eq!(state.queued_bytes(), 12);

    let state_in_callback = Rc::clone(&state);
    let sink_in_callback = Rc::clone(&sink);

    sink.set_on_complete(move |_| state_in_callback.handle_end(sink_in_callback.as_ref()));
    state.handle_batch_receival(sink.as_ref());

    assert!(state.is_writable());
    assert_eq!(state.queued_bytes(), 0);
    assert_eq!(sink.completed(), vec![7]);
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.detach_count(), 1);

    state.resume(sink.as_ref());
    state.disconnect(sink.as_ref(), true);
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects().len(), 1);
}

#[test]
fn should_not_send_ack_or_echo_disconnect_after_peer_disconnect_or_close() {
    let state = Rc::new(PortState::default());
    let sink = Rc::new(StubSink::default());

    state.handle_batch(sink.as_ref(), || state.pause());

    let state_in_callback = Rc::clone(&state);
    let sink_in_callback = Rc::clone(&sink);

    sink.set_on_disconnect(move |_| {
        state_in_callback.handle_end(sink_in_callback.as_ref());
        state_in_callback.resume(sink_in_callback.as_ref());
    });
    state.handle_peer_disconnect(sink.as_ref(), ErrorCode::Panic);

    assert_eq!(sink.end_reason(), Some(ErrorCode::Panic));
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects(), Vec::new());
    assert_eq!(sink.detach_count(), 1);

    state.disconnect(sink.as_ref(), true);
    assert_eq!(sink.disconnects(), Vec::new());

    let close_state = Rc::new(PortState::default());
    let close_sink = Rc::new(StubSink::default());

    close_state.handle_batch(close_sink.as_ref(), || close_state.pause());

    let close_state_cb = Rc::clone(&close_state);
    let close_sink_cb = Rc::clone(&close_sink);

    close_sink.set_on_disconnect(move |_| {
        close_state_cb.handle_end(close_sink_cb.as_ref());
        close_state_cb.resume(close_sink_cb.as_ref());
    });
    close_state.handle_close(close_sink.as_ref());

    assert_eq!(close_sink.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(close_sink.ack_count(), 0);
    assert_eq!(close_sink.disconnects(), Vec::new());
    assert_eq!(close_sink.detach_count(), 1);

    close_state.disconnect(close_sink.as_ref(), true);
    assert_eq!(close_sink.disconnects(), Vec::new());
}

#[test]
fn should_ignore_late_batch_and_late_ack_after_handle_end() {
    let state = PortState::default();
    let sink = StubSink::default();

    assert!(matches!(
        state.submit(16, 3, &sink, || true),
        Submission::Pending
    ));
    state.handle_end(&sink);

    assert!(state.is_disconnected());
    assert_eq!(state.queued_bytes(), 0);
    assert!(state.is_writable());
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.detach_count(), 1);

    let mut received = false;

    state.handle_batch(&sink, || received = true);
    state.handle_batch_receival(&sink);
    state.handle_peer_disconnect(&sink, ErrorCode::Panic);

    assert!(!received);
    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.completed(), Vec::<u64>::new());
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.detach_count(), 1);
}

#[test]
fn should_ignore_stray_acks_while_live() {
    let state = PortState::default();
    let sink = StubSink::default();

    state.handle_batch_receival(&sink);

    assert_eq!(sink.ack_count(), 0);
    assert_eq!(sink.disconnects(), Vec::new());
    assert_eq!(sink.completed(), Vec::<u64>::new());
    assert_eq!(sink.detach_count(), 0);
}

#[test]
fn should_keep_sibling_transport_and_aliases_unaffected_when_one_transport_ends() {
    let ending = PortPair::create();
    let healthy = PortPair::create();
    let (mut healthy_peer_relay, healthy_peer_port) =
        PortPair::spawn_relay(&healthy.peer, 7, Role::Client);
    let (mut healthy_local_relay, healthy_local_port) =
        PortPair::spawn_relay(&healthy.local, 7, Role::Provider);

    // Dropping either unused half would close a relay when it is next polled.
    let (mut healthy_sender, _peer_receiver) = healthy_peer_port.split();
    let (_local_sender, mut healthy_receiver) = healthy_local_port.split();

    let announce = PortPair::encode_ping_batch(7, 1, Some(1));

    assert!(matches!(
        PortPair::poll_now(healthy_sender.send(&announce)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut healthy_peer_relay);

    healthy.pump();

    let Poll::Ready(Some(first)) = PortPair::poll_now(healthy_receiver.take_pending()) else {
        panic!("expected first healthy batch");
    };

    first.acknowledge();
    assert!(PortPair::poll_relay(&mut healthy_local_relay).is_pending());
    healthy.pump();
    assert_eq!(healthy.local.driver().log().ack_count(), 1);

    let (mut ending_relay, ending_port) = PortPair::spawn_relay(&ending.peer, 7, Role::Client);
    let (mut ending_sender, _) = ending_port.split();
    let failing = PortPair::encode_ping_batch(7, 9, Some(1));

    ending.local.driver().set_on_receive(|transport, _| {
        transport.downgrade().handle_disconnect();
    });
    assert!(matches!(
        PortPair::poll_now(ending_sender.send(&failing)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut ending_relay);

    ending.pump();

    assert_eq!(ending.local.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(ending.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(ending.local.driver().log().ack_count(), 0);
    assert_eq!(
        ending.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );

    assert_eq!(healthy.local.end_reason(), None);
    assert_eq!(healthy.peer.end_reason(), None);

    let follow_up = PortPair::encode_alias_ping_batch(1);

    healthy
        .local
        .driver()
        .state()
        .handle_batch(healthy.local.driver(), || {
            healthy.local.downgrade().receive(follow_up);
        });

    let Poll::Ready(Some(second)) = PortPair::poll_now(healthy_receiver.take_pending()) else {
        panic!("expected aliased follow-up batch on healthy transport");
    };

    second.acknowledge();
    assert!(PortPair::poll_relay(&mut healthy_local_relay).is_pending());
    healthy.pump();
    assert_eq!(healthy.local.driver().log().ack_count(), 2);
    assert_eq!(healthy.local.end_reason(), None);
    assert_eq!(healthy.peer.end_reason(), None);
    assert_eq!(healthy.local.driver().log().disconnects(), Vec::new());
}

#[test]
fn should_clean_up_when_posting_batch_or_ack_fails() {
    let state = PortState::default();
    let sink = StubSink::default();

    assert!(matches!(
        state.submit(16, 1, &sink, || false),
        Submission::Failure(ErrorCode::ConnectionLoss)
    ));
    assert!(state.is_writable());
    assert_eq!(state.queued_bytes(), 0);
    assert_eq!(sink.detach_count(), 1);
    assert_eq!(sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    assert_eq!(sink.failed_writes(), vec![(1, FailureCategory::Write)]);
    assert!(matches!(
        state.submit(16, 2, &sink, || true),
        Submission::Failure(ErrorCode::ConnectionLoss)
    ));
    assert_eq!(sink.failed_writes(), vec![(1, FailureCategory::Write)]);

    let ack_state = PortState::default();
    let ack_sink = StubSink::default();

    ack_sink.fail_acks();
    ack_state.handle_batch(&ack_sink, || {});

    assert_eq!(ack_sink.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(ack_sink.failed_writes(), Vec::new());
    assert_eq!(ack_sink.detach_count(), 1);
    assert_eq!(ack_sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
    ack_state.disconnect(&ack_sink, true);
    assert_eq!(ack_sink.disconnects(), vec![ErrorCode::ConnectionLoss]);
}

#[test]
fn should_detach_and_clear_pending_bytes_without_echoing_disconnect_on_close_event() {
    let pair = PortPair::create();
    let (mut local_relay, local_port) = PortPair::spawn_relay(&pair.local, 1, Role::Client);
    let (mut local_sender, _) = local_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);

    assert!(matches!(
        PortPair::poll_now(local_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut local_relay);

    pair.scheduler.run_deferred();
    assert!(pair.local.driver().queued_bytes() > 0);

    pair.local.driver().deliver_close();

    assert_eq!(
        pair.local.end_details(),
        Some(TransportEnd {
            reason: ErrorCode::ConnectionLoss,
            failure: None,
        })
    );
    assert_eq!(pair.local.driver().queued_bytes(), 0);
    assert!(pair.local.driver().is_writable());
    assert!(!pair.local.driver().log().listeners_attached());
    assert_eq!(pair.local.driver().log().disconnects(), Vec::new());

    drop(pair.local);
    assert_eq!(pair.peer.end_reason(), None);
}

#[cfg(feature = "security")]
#[test]
fn should_disconnect_peer_when_forged_secure_batch_ends_transport_during_receive() {
    let local_security = duplex_transport::Security::new(duplex_transport::SecurityRole::Responder);
    let peer_security = duplex_transport::Security::new(duplex_transport::SecurityRole::Initiator);
    let (pair, owner) = PortPair::prepare_secure(local_security, peer_security);

    owner.start().unwrap();

    pair.pump();
    assert_eq!(pair.local.end_reason(), None);
    assert_eq!(pair.peer.end_reason(), None);

    let (mut peer_relay, peer_port) = PortPair::spawn_relay(&pair.peer, 1, Role::Client);
    let (mut peer_sender, _) = peer_port.split();
    let batch = PortPair::encode_ping_batch(1, 1, None);
    let acks_before = pair.local.driver().log().ack_count();

    assert!(matches!(
        PortPair::poll_now(peer_sender.send(&batch)),
        Poll::Ready(Ok(()))
    ));

    let _ = PortPair::poll_relay(&mut peer_relay);

    pair.scheduler.run_deferred();
    assert!(!pair.peer.driver().is_writable());

    let mut forged = vec![CORE_MAJOR, 1];

    forged.extend_from_slice(&[0xff; 30]);
    pair.local
        .driver()
        .state()
        .handle_batch(pair.local.driver(), || {
            pair.local.downgrade().receive(forged);
        });

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::Insecure));
    assert_eq!(pair.local.driver().log().ack_count(), acks_before);
    assert_eq!(
        pair.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );
    assert!(!pair.local.driver().log().listeners_attached());

    pair.pump();

    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
    assert_eq!(pair.peer.driver().queued_bytes(), 0);
    assert!(pair.peer.driver().is_writable());
    assert_eq!(
        PortPair::poll_drain(&pair.peer),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
}

#[cfg(feature = "security")]
#[test]
fn should_disconnect_on_security_startup_failure() {
    let failing = duplex_transport::Security::new(duplex_transport::SecurityRole::Initiator)
        .with_entropy(|_| Err(duplex_transport::EntropyUnavailable));
    let peer = duplex_transport::Security::new(duplex_transport::SecurityRole::Responder);
    let (pair, owner) = PortPair::prepare_secure(failing, peer);

    assert_eq!(
        owner.start().err(),
        Some(duplex_transport::StartError(ErrorCode::Insecure))
    );

    assert_eq!(pair.local.end_reason(), Some(ErrorCode::Insecure));
    assert!(!pair.local.driver().log().listeners_attached());
    assert_eq!(
        pair.local.driver().log().disconnects(),
        vec![ErrorCode::ConnectionLoss]
    );

    pair.pump();

    assert_eq!(pair.peer.end_reason(), Some(ErrorCode::ConnectionLoss));
}
