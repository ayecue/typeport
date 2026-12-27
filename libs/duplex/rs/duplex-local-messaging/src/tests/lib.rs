#[path = "support/lib.rs"]
mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll};

use duplex_core::ErrorCode;
use support::CountingWaker;

use crate::PortError;
use crate::slot::PortSlot;

#[test]
fn should_roundtrip_batch_and_require_ack_before_next_send() {
    let slot = PortSlot::default();
    let (waker, _wake_count) = CountingWaker::create();
    let context = Context::from_waker(&waker);

    assert!(!slot.has_pending());
    assert!(!slot.is_closed());
    assert_eq!(slot.poll_available(&context), Poll::Ready(()));

    let committed = Rc::new(Cell::new(false));
    let committed_in_callback = Rc::clone(&committed);

    assert_eq!(
        slot.try_send(vec![1, 2, 3], move || committed_in_callback.set(true)),
        Ok(())
    );
    assert!(committed.get());
    assert!(slot.has_pending());
    assert_eq!(slot.poll_available(&context), Poll::Pending);

    let rejected_commit_ran = Rc::new(Cell::new(false));
    let rejected_commit_flag = Rc::clone(&rejected_commit_ran);

    assert_eq!(
        slot.try_send(vec![4], move || rejected_commit_flag.set(true)),
        Err(PortError::Rejection(ErrorCode::Overload))
    );
    assert!(!rejected_commit_ran.get());

    assert_eq!(
        slot.poll_receive(&context),
        Poll::Ready(Some(vec![1, 2, 3]))
    );
    assert!(slot.has_pending());
    assert_eq!(
        slot.try_send(vec![5], || {}),
        Err(PortError::Rejection(ErrorCode::Overload))
    );

    slot.acknowledge();
    assert!(!slot.has_pending());
    assert_eq!(slot.poll_available(&context), Poll::Ready(()));
    assert_eq!(slot.try_send(vec![6], || {}), Ok(()));
}

#[test]
fn should_deliver_close_batch_once_after_acknowledging_inflight_batch() {
    let slot = PortSlot::default();
    let (waker, _wake_count) = CountingWaker::create();
    let context = Context::from_waker(&waker);

    slot.try_send(vec![1], || {}).expect("first batch sends");
    assert_eq!(slot.poll_receive(&context), Poll::Ready(Some(vec![1])));

    slot.close_sender(Some(vec![9, 9]));
    assert!(slot.is_closed());
    assert_eq!(
        slot.try_send(vec![2], || {}),
        Err(PortError::Closed(ErrorCode::ConnectionLoss))
    );
    assert_eq!(slot.poll_receive(&context), Poll::Pending);

    slot.acknowledge();
    assert_eq!(slot.poll_receive(&context), Poll::Ready(Some(vec![9, 9])));
    assert_eq!(slot.poll_receive(&context), Poll::Ready(None));
}

#[test]
fn should_distinguish_sealed_and_receiver_closed_slots_and_wake_waiters() {
    let sealed = PortSlot::default();
    let (sender_waker, sender_wakes) = CountingWaker::create();
    let (receiver_waker, receiver_wakes) = CountingWaker::create();

    assert_eq!(
        sealed.poll_available(&Context::from_waker(&sender_waker)),
        Poll::Ready(())
    );
    sealed.register(&Context::from_waker(&receiver_waker));

    sealed.seal();
    assert!(!sealed.is_closed());
    assert_eq!(receiver_wakes.load(Ordering::SeqCst), 1);
    assert_eq!(sender_wakes.load(Ordering::SeqCst), 0);
    assert_eq!(
        sealed.try_send(vec![1], || {}),
        Err(PortError::Closed(ErrorCode::ConnectionLoss))
    );

    sealed.close_receiver();
    assert!(sealed.is_closed());
    assert_eq!(receiver_wakes.load(Ordering::SeqCst), 1);
    assert_eq!(sender_wakes.load(Ordering::SeqCst), 1);

    let abandoned = PortSlot::default();

    abandoned.try_send(vec![1, 2], || {}).expect("batch sends");
    abandoned.close_receiver();
    assert!(!abandoned.has_pending());
    assert_eq!(
        abandoned.poll_receive(&Context::from_waker(&receiver_waker)),
        Poll::Ready(None)
    );
}
