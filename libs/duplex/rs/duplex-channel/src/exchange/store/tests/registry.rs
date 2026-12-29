#[path = "support/registry.rs"]
mod support;

use std::task::Poll;
use std::time::Duration;

use duplex_core::ConnectionId;
use duplex_core::definition::ErrorCode;
use duplex_transport::Error;
use support::StoreFixture;

use crate::codec::Body;
use crate::exchange::Event;
use crate::exchange::store::{
    Arrival, CancelState, Entry, ExchangeStore, Flow, InboundState, MESSAGE_STREAM, OutboundState,
    ReceiveWindow, ResponseAction, StreamPair,
};

#[test]
fn should_reject_stale_settlement() {
    let store = ExchangeStore::default();
    let entry = Entry::new(
        1,
        Flow::Outbound(OutboundState::Queue(StoreFixture::create_message(), None)),
        None,
    )
    .with_refs(1);
    let (id, _) = store.insert_outbound(4, entry, true).unwrap();

    assert_eq!(
        store.streams().deliver_outbound_response_segment(
            id,
            false,
            Event::Error(Error::Rejection(ErrorCode::MalformedMessage)),
            false,
            false,
        ),
        ResponseAction::Ignore
    );
    assert!(!store.handles().queue_settlement(
        id,
        Event::End(Body::from_chunk(Vec::new())),
        &Error::ChannelEnd(ErrorCode::ClosedChannel),
    ));

    let _ = store.dequeue_message().unwrap();

    assert!(!store.finish_dispatch(id));
    store
        .handles()
        .release_all(&Error::ChannelEnd(ErrorCode::ConnectionLoss));

    assert_eq!(
        store.streams().deliver_outbound_response_segment(
            id,
            false,
            Event::End(Body::from_chunk(Vec::new())),
            false,
            false,
        ),
        ResponseAction::Ignore
    );
    assert!(!store.handles().queue_settlement(
        id,
        Event::End(Body::from_chunk(Vec::new())),
        &Error::ChannelEnd(ErrorCode::ClosedChannel),
    ));
    store.handles().settle_response(id);

    assert!(matches!(
        StoreFixture::poll_outcome(&store, id),
        Poll::Ready(Event::Error(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    ));
}

#[test]
fn should_abort_cancellation_when_state_changes_before_commit() {
    let store = ExchangeStore::default();

    let entry = Entry::new(1, Flow::Outbound(OutboundState::Dispatch(None)), None).with_refs(1);
    let (id, _) = store.insert_outbound(4, entry, false).unwrap();

    assert!(!store.finish_dispatch(id));
    assert_eq!(
        store.handles().outbound_cancel_state(id),
        Some(CancelState::InFlight)
    );
    store.handles().settle_immediate(
        id,
        Event::End(Body::from_chunk(vec![1, 2, 3])),
        &Error::ChannelEnd(ErrorCode::ClosedChannel),
    );
    assert_eq!(
        store.handles().apply_outbound_cancel(
            id,
            &Error::Rejection(ErrorCode::Cancellation),
            CancelState::InFlight,
            true,
        ),
        None
    );
    assert!(matches!(
        StoreFixture::poll_outcome(&store, id),
        Poll::Ready(Event::End(body)) if body.bytes() == [1, 2, 3]
    ));
}

#[test]
fn should_preserve_queue_count_after_dispatch() {
    let store = ExchangeStore::default();
    let queued_entry = Entry::new(
        1,
        Flow::Outbound(OutboundState::Queue(StoreFixture::create_message(), None)),
        None,
    )
    .with_refs(1);
    let (queued_id, _) = store.insert_outbound(4, queued_entry, true).unwrap();

    assert_eq!(
        store.handles().outbound_cancel_state(queued_id),
        Some(CancelState::BeforeDispatch)
    );
    assert_eq!(store.queue_len(), 1);

    let _ = store.dequeue_message().unwrap();

    assert_eq!(store.queue_len(), 0);
    assert_eq!(
        store.handles().apply_outbound_cancel(
            queued_id,
            &Error::Rejection(ErrorCode::Cancellation),
            CancelState::BeforeDispatch,
            false,
        ),
        None
    );
    assert_eq!(store.queue_len(), 0);
    assert_eq!(
        store.handles().outbound_cancel_state(queued_id),
        Some(CancelState::InFlight)
    );
}

#[test]
fn should_refresh_the_paused_response_timeout_on_request_activity() {
    use std::task::{Context, Waker};

    use crate::exchange::OutputHandle;

    let store = ExchangeStore::default();
    let streams = StreamPair::create(1, Some(ReceiveWindow::new(4, None)), Some(0));
    let ready = InboundState::Ready {
        connection: ConnectionId::FIRST,
        body: Body::from_chunk(Vec::new()),
        deadline: Some(Duration::from_secs(10)),
    };
    let entry = Entry::new(1, Flow::Inbound(ready), streams);
    let Arrival::New(id) = store.accept_request(7, 4, entry) else {
        panic!("expected new inbound entry");
    };

    store
        .begin_dispatch(id, 4, |_| Some(((), 2)))
        .unwrap()
        .unwrap();

    let mut context = Context::from_waker(Waker::noop());

    assert!(
        store
            .streams()
            .poll_output(id, &mut context, OutputHandle::poll_available)
            .is_pending()
    );
    store
        .deadlines()
        .pause_timeout(id, || Some(Duration::from_secs(8)));
    store
        .streams()
        .record_activity(id, Duration::from_secs(9), Duration::from_secs(10))
        .unwrap();
    assert_eq!(store.deadlines().next_deadline(), None);
    store.streams().grant_credit(false, 7, 1, |grant| {
        assert_eq!(
            store
                .deadlines()
                .resume_timeout(grant, || Some(Duration::from_secs(30))),
            Some(Duration::from_secs(40))
        );
    });
    assert_eq!(
        store.deadlines().next_deadline(),
        Some(Duration::from_secs(40))
    );
}

#[test]
fn should_preserve_inbound_item_count_when_input_closes_before_push() {
    let store = ExchangeStore::default();
    let streams = StreamPair::create(1, Some(ReceiveWindow::new(4, None)), None);
    let ready = InboundState::Ready {
        connection: ConnectionId::FIRST,
        body: Body::from_chunk(Vec::new()),
        deadline: Some(Duration::from_secs(10)),
    };
    let entry = Entry::new(1, Flow::Inbound(ready), streams).with_refs(2);
    let Arrival::New(id) = store.accept_request(7, 4, entry) else {
        panic!("expected new inbound entry");
    };

    assert_eq!(
        store.deadlines().next_deadline(),
        Some(Duration::from_secs(10))
    );
    assert_eq!(
        store.deadlines().collect_due(Duration::from_secs(10)),
        vec![id]
    );

    assert!(store.streams().push_inbound_stream_event(
        id,
        Event::Item(Body::from_chunk(vec![1])),
        true,
    ));
    assert_eq!(
        store
            .streams()
            .inbound_stream_target(7, |_, _| Ok(()))
            .map(|(_, _, _, count)| count),
        Some(1)
    );

    store.handles().release_input(id);
    assert_eq!(
        store.streams().inbound_stream_target(7, |_, _| Ok(())),
        None
    );

    assert!(!store.streams().push_inbound_stream_event(
        id,
        Event::Error(Error::Rejection(ErrorCode::MalformedMessage)),
        false,
    ));
    assert!(!store.streams().push_inbound_stream_event(
        id,
        Event::Item(Body::from_chunk(vec![2])),
        true,
    ));
    assert_eq!(store.item_count(id, MESSAGE_STREAM), Some(2));
}

#[test]
fn should_report_busy_occupancy_during_a_conflicting_exchange_borrow() {
    use duplex_transport::{Busy, HandshakeState};

    use crate::ChannelOccupancy;

    let store = ExchangeStore::default();
    let mut occupancy = ChannelOccupancy {
        handshake_state: Ok(HandshakeState::Success),
        preconnection_messages: Err(Busy),
        outbound_requests: Err(Busy),
        inbound_requests: Err(Busy),
        awaiting_credit: Some(Err(Busy)),
    };
    let before = occupancy;
    let borrow = store.inner.borrow_mut();

    store.sample(&mut occupancy);
    assert_eq!(occupancy, before);
    drop(borrow);
    store.sample(&mut occupancy);
    assert_eq!(occupancy.outbound_requests, Ok(0));
    assert_eq!(occupancy.awaiting_credit, Some(Ok(0)));
}
