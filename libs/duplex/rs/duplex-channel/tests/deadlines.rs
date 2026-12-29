use std::cell::RefCell;
use std::pin::pin;
use std::task::{Context, Poll};

use duplex_core::{ErrorCode, Message as _};
use duplex_metrics_channel::ChannelMetricsExt as _;
use duplex_test_support::Recorder;
use duplex_test_support::binary::BinaryCodec;
use duplex_test_support::fixtures::calculator_provider::Sum;
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_transport::Error;

use crate::support::deadlines::DeadlineFixture;
use crate::support::lifecycle::{CallbackWaker, MAX_BUFFERED_BYTES};
use crate::support::streams::StreamFixture;

#[test]
fn should_resume_the_remaining_timeout_on_grant_or_drop() {
    for grant in [false, true] {
        let fixture = DeadlineFixture::new();
        let mut writer = fixture.start_count(0);
        let metrics = fixture.calculator.metrics().unwrap();

        Executor::poll_ready_output(writer.send(1)).unwrap();
        fixture.advance(800);

        let mut send = Box::pin(writer.send(2));

        assert!(Executor::poll(&mut send).is_pending());
        fixture.advance(1250);
        fixture.receive(Frame::ResponseCredit { id: 0, count: 0 });
        assert!(Executor::poll(&mut send).is_pending());
        fixture.advance(250);
        assert_eq!(fixture.count_timeouts(0), 0);
        assert_eq!(
            metrics.read_detailed().gauges.unwrap().awaiting_credit,
            Some(Ok(1))
        );
        if grant {
            fixture.receive(Frame::ResponseCredit { id: 0, count: 1 });
        } else {
            drop(send);
        }

        assert_eq!(
            metrics.read_detailed().gauges.unwrap().awaiting_credit,
            Some(Ok(0))
        );
        fixture.advance(199);
        assert_eq!(fixture.count_timeouts(0), 0);
        fixture.advance(1);
        assert_eq!(fixture.count_timeouts(0), 1);
    }
}

#[test]
fn should_resume_a_dropped_credit_wait_before_the_first_timer_fires() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);

    Executor::poll_ready_output(writer.send(1)).unwrap();
    fixture.advance(200);
    {
        let mut send = pin!(writer.send_all([2u32]));

        assert!(Executor::poll(&mut send).is_pending());
        fixture.advance(500);
    }

    fixture.advance(799);
    assert!(!writer.is_complete());
    fixture.advance(1);
    assert!(writer.is_complete());
    assert_eq!(fixture.count_timeouts(0), 1);
}

#[test]
fn should_schedule_a_resumed_timeout_before_another_active_exchange() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);
    let requests = StreamFixture::store_sum_exchanges(&fixture.calculator);

    Executor::poll_ready_output(writer.send(1)).unwrap();
    fixture.advance(800);

    let mut send = pin!(writer.send(2));

    assert!(Executor::poll(&mut send).is_pending());
    fixture.advance(400);
    fixture.receive(Frame::Message {
        type_id: Sum::ID,
        id: Some(1),
        body: BinaryCodec::encode_bytes(&Sum {}),
    });
    assert_eq!(requests.borrow().len(), 1);
    fixture.advance(100);
    fixture.receive(Frame::ResponseCredit { id: 0, count: 1 });
    fixture.advance(199);
    assert_eq!(fixture.count_timeouts(0), 0);
    fixture.advance(1);
    assert_eq!(fixture.count_timeouts(0), 1);
    fixture.advance(699);
    assert_eq!(fixture.count_timeouts(1), 0);
    fixture.advance(1);
    assert_eq!(fixture.count_timeouts(1), 1);
    assert_eq!(fixture.count_timeouts(0), 1);
}

#[test]
fn should_count_time_waiting_for_transport_after_credit_returns() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);
    let driver = fixture.transport.driver();

    Executor::poll_ready_output(writer.send(1)).unwrap();

    let mut send = pin!(writer.send(2));

    assert!(Executor::poll(&mut send).is_pending());
    fixture.advance(900);
    driver.set_pressure(MAX_BUFFERED_BYTES);
    fixture.receive(Frame::ResponseCredit { id: 0, count: 1 });
    fixture.advance(999);
    assert!(Executor::poll(&mut send).is_pending());
    fixture.advance(1);
    driver.set_pressure(0);
    fixture.transport.downgrade().resume_writes();
    assert_eq!(
        Executor::poll(&mut send),
        Poll::Ready(Err(Error::Rejection(ErrorCode::Timeout)))
    );
}

#[test]
fn should_observe_credit_granted_while_pausing_the_timeout() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);

    Executor::poll_ready_output(writer.send(1)).unwrap();
    fixture.advance(800);
    fixture.receive_on_schedule(Frame::ResponseCredit { id: 0, count: 1 });
    {
        let mut send = pin!(writer.send(2));

        assert!(Executor::poll(&mut send).is_pending());
        fixture.advance(0);
        assert_eq!(Executor::poll(&mut send), Poll::Ready(Ok(())));
    }

    fixture.advance(999);
    assert!(!writer.is_complete());
    fixture.advance(1);
    assert_eq!(fixture.count_timeouts(0), 1);
}

#[test]
fn should_cancel_once_while_resuming_the_timeout() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);

    Executor::poll_ready_output(writer.send(1)).unwrap();
    {
        let mut send = pin!(writer.send(2));

        assert!(Executor::poll(&mut send).is_pending());
        fixture.advance(1200);
        fixture.receive_on_schedule(Frame::Cancel { id: 0 });
        fixture.receive(Frame::ResponseCredit { id: 0, count: 1 });
        assert_eq!(
            Executor::poll(&mut send),
            Poll::Ready(Err(Error::Rejection(ErrorCode::Cancellation)))
        );
    }

    assert!(writer.is_complete());
    fixture.advance(2000);
    assert_eq!(fixture.count_failures(0, ErrorCode::Cancellation), 1);
    assert_eq!(fixture.count_timeouts(0), 0);
}

#[test]
fn should_end_a_paused_credit_wait_on_disconnect() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);

    Executor::poll_ready_output(writer.send(1)).unwrap();

    let mut send = pin!(writer.send(2));

    assert!(Executor::poll(&mut send).is_pending());
    fixture.receive(Frame::Close {
        reason: ErrorCode::ConnectionLoss.into(),
    });
    assert_eq!(
        Executor::poll(&mut send),
        Poll::Ready(Err(Error::ChannelEnd(ErrorCode::ConnectionLoss)))
    );
    fixture.advance(2000);
    assert_eq!(fixture.count_timeouts(0), 0);
}

#[test]
fn should_time_bulk_sends_from_the_last_item_and_stop_at_first_exhaustion() {
    let fixture = DeadlineFixture::new();
    let mut writer = fixture.start_count(0);
    let mut calls = 0;

    fixture.receive(Frame::ResponseCredit { id: 0, count: 2 });

    let items = std::iter::from_fn(|| {
        calls += 1;

        match calls {
            1 => {
                fixture.advance(200);

                Some(1u32)
            }
            2 => {
                fixture.advance(500);

                None
            }
            _ => panic!("polled after the iterator returned None"),
        }
    });

    Executor::poll_ready_output(writer.send_all(items)).unwrap();
    assert_eq!(calls, 2);
    fixture.advance(499);
    assert!(!writer.is_complete());
    fixture.advance(1);
    assert!(writer.is_complete());
    assert_eq!(fixture.count_timeouts(0), 1);
}

#[test]
fn should_handle_cancellation_during_response_clock_reads() {
    for bulk in [false, true] {
        let fixture = DeadlineFixture::new();
        let mut writer = fixture.start_count(0);

        fixture.receive_on_schedule(Frame::Cancel { id: 0 });

        let result = if bulk {
            Executor::poll_ready_output(writer.send_all([1u32]))
        } else {
            Executor::poll_ready_output(writer.send(1))
        };

        assert_eq!(result, Err(Error::Rejection(ErrorCode::Cancellation)));
    }
}

#[test]
fn should_handle_cancellation_during_request_clock_reads() {
    let fixture = DeadlineFixture::new();
    let requests = StreamFixture::store_sum_exchanges(&fixture.calculator);

    fixture.receive(Frame::Message {
        type_id: Sum::ID,
        id: Some(0),
        body: BinaryCodec::encode_bytes(&Sum {}),
    });

    let (mut input, _response) = requests.borrow_mut().pop().unwrap();

    fixture.receive_on_schedule(Frame::Cancel { id: 0 });
    fixture.receive(Frame::MessageItem {
        id: 0,
        body: BinaryCodec::encode_bytes(&10i64),
    });
    assert_eq!(
        Executor::poll_ready_output(input.next()),
        Some(Err(Error::Rejection(ErrorCode::Cancellation)))
    );
}

#[test]
fn should_recheck_an_exchange_refreshed_during_another_timeout() {
    thread_local! {
        static REFRESH: RefCell<Option<Box<dyn FnOnce()>>> = RefCell::default();
    }

    let fixture = DeadlineFixture::new();
    let requests = StreamFixture::store_sum_exchanges(&fixture.calculator);

    fixture.receive(Frame::Message {
        type_id: Sum::ID,
        id: Some(0),
        body: BinaryCodec::encode_bytes(&Sum {}),
    });

    let (mut terms, _response) = requests.borrow_mut().pop().unwrap();
    let mut writer = fixture.start_count(1);
    let waker = CallbackWaker::create(|| REFRESH.with(|slot| slot.take().unwrap()()));
    let (writers, save) = Recorder::create();

    assert!(
        pin!(terms.next())
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
    );
    REFRESH.with(|slot| {
        slot.replace(Some(Box::new(move || {
            Executor::poll_ready_output(writer.send(1)).unwrap();
            save(writer);
        })))
    });
    fixture.advance(1000);
    assert_eq!(fixture.count_timeouts(0), 1);
    assert_eq!(fixture.count_timeouts(1), 0);
    assert!(!writers.borrow()[0].is_complete());
    fixture.advance(1000);
    assert_eq!(fixture.count_timeouts(1), 1);
}
