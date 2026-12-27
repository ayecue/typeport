#[path = "support/mod.rs"]
mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_test_support::Recorder;
use support::{LIMIT, LongPollFixture, SWEEP_PERIOD, WAIT_DURATION};

use super::Session;
use crate::test_support::CalculatorFixture;

#[test]
fn should_reject_a_record_larger_than_the_http_limit() {
    use duplex_core::ErrorCode;
    use duplex_transport::{Driver, Submission};

    use crate::{HttpDriver, LongPoll};

    let client = Rc::new(Session::new(4));
    let driver = HttpDriver::<LongPoll>::new(client.clone());

    client.connect(Box::new(|_| {}), Box::new(|| {}), Box::new(|| {}));

    assert!(matches!(
        driver.submit(vec![1, 2, 3].into(), 1),
        Submission::Failure(ErrorCode::Overload)
    ));
    assert_eq!(client.backlog().last_sequence(), 0);
    assert_eq!(driver.queued_bytes(), 0);
}

#[test]
fn should_reserve_capacity_until_a_stalled_poller_collects_the_records() {
    use duplex_channel::ChannelOptions;
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use duplex_transport::{Driver, Transport};

    use crate::{HttpDriver, LongPoll};

    duplex_test_support::local::LocalRuntime::run(async {
        let limit = 16 * 1024 * 1024;
        let client = Rc::new(Session::new(limit + 1024));
        let owner = Transport::prepare(
            HttpDriver::<LongPoll>::new(client.clone()),
            duplex_transport::TransportOptions::default(),
        );
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = owner.start().unwrap();

        assert!(client.send(&vec![0; limit]));
        assert!(transport.driver().notifies_capacity());
        client.receive(CalculatorFixture::open_request().into());
        assert!(channel.connection().is_none());
        assert!(client.deliver_records(0).is_some());
        assert!(channel.connection().is_some());
        assert!(!client.backlog().is_overloaded());
    });
}

#[test]
fn should_resume_a_reply_only_after_the_peer_releases_retained_records() {
    use duplex_channel::ChannelOptions;
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use duplex_transport::{Driver, Transport};

    use crate::{HttpDriver, LongPoll};

    duplex_test_support::local::LocalRuntime::run(async {
        let client = Rc::new(Session::new(128));
        let owner = Transport::prepare(
            HttpDriver::<LongPoll>::new(client.clone()),
            duplex_transport::TransportOptions::default(),
        );
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = owner.start().unwrap();
        let driver = transport.driver();

        tokio::time::timeout(Duration::from_secs(1), async {
            while client.backlog().last_sequence() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        let available = driver.record_capacity().unwrap().available;

        assert!(client.send(&vec![0; available]));
        assert_eq!(driver.record_capacity().unwrap().available, 0);
        client.receive(CalculatorFixture::open_request().into());
        assert_eq!(client.backlog().last_sequence(), 2);

        let retained = client.deliver_records(0).unwrap();

        assert_eq!(driver.queued_bytes(), 0);
        assert_eq!(driver.record_capacity().unwrap().available, 0);
        assert!(driver.notifies_capacity());
        assert_eq!(client.deliver_records(0).unwrap(), retained);
        client.acknowledge(2);
        assert_eq!(client.backlog().last_sequence(), 3);
        assert!(driver.queued_bytes() > 0);
        client.acknowledge(2);
        assert_eq!(client.backlog().last_sequence(), 3);
        assert!(channel.connection().is_some());
        assert_eq!(transport.end_reason(), None);
        assert!(!client.backlog().is_overloaded());
    });
}

#[test]
fn should_end_on_a_synchronous_reply_over_the_retained_limit() {
    use duplex_channel::ChannelOptions;
    use duplex_core::ErrorCode;
    use duplex_test_support::fixtures::calculator_provider::Calculator;
    use duplex_transport::Transport;

    use crate::{HttpDriver, LongPoll};

    duplex_test_support::local::LocalRuntime::run(async {
        let client = Rc::new(Session::new(20));
        let owner = Transport::prepare(
            HttpDriver::<LongPoll>::new(client.clone()),
            duplex_transport::TransportOptions::default(),
        );
        let channel = duplex_provider::Provider::<Calculator, _>::new(
            owner.transport(),
            ChannelOptions::without_health_checks(),
        )
        .listen()
        .unwrap();
        let transport = owner.start().unwrap();

        tokio::time::timeout(Duration::from_secs(1), async {
            while client.backlog().last_sequence() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert_eq!(client.backlog().last_sequence(), 1);
        client.receive(CalculatorFixture::open_request().into());
        transport.downgrade().resume_writes();
        assert!(client.backlog().is_overloaded());
        assert_eq!(channel.close_reason(), Some(ErrorCode::Overload));
        client.disconnect();
        assert_eq!(channel.close_reason(), Some(ErrorCode::Overload));
        assert_eq!(client.backlog().last_sequence(), 1);
    });
}

#[test]
fn should_count_outstanding_bytes_only_until_handoff() {
    use duplex_transport::Driver;

    use crate::{HttpDriver, LongPoll};

    let client = Rc::new(Session::new(LIMIT));
    let driver = HttpDriver::<LongPoll>::new(client.clone());
    let progress = Rc::new(std::cell::Cell::new(0));

    client.connect(
        Box::new(|_| {}),
        Box::new(|| {}),
        Box::new({
            let progress = Rc::clone(&progress);
            let weak = Rc::downgrade(&client);

            move || {
                assert_eq!(weak.upgrade().unwrap().backlog().outstanding_bytes(), 0);
                progress.update(|count| count + 1);
            }
        }),
    );
    client.send(&[1, 2, 3]);
    assert_eq!(driver.queued_bytes(), 5);

    let response = client.deliver_records(0).unwrap();

    assert_eq!(driver.queued_bytes(), 0);
    assert_eq!(client.deliver_records(0).unwrap(), response);
    assert_eq!(progress.get(), 1);
    client.rewind_last_batch(0);
    client.send(&[4]);
    assert_eq!(driver.queued_bytes(), 3);

    let replay = client.deliver_records(0).unwrap();

    assert!(replay.starts_with(&response));
    assert_eq!(driver.queued_bytes(), 0);
    assert_eq!(progress.get(), 2);
}

#[test]
fn should_hand_what_the_client_posts_to_its_transport_until_it_disconnects() {
    let client = Session::new(LIMIT);
    let (records, record) = Recorder::create();
    let disconnect_flag = Rc::new(RefCell::new(false));

    client.connect(
        Box::new(move |batch| record(batch.as_slice().to_vec())),
        Box::new({
            let disconnect_flag = Rc::clone(&disconnect_flag);

            move || *disconnect_flag.borrow_mut() = true
        }),
        Box::new(|| {}),
    );

    client.receive([7][..].into());
    client.disconnect();
    client.receive([8][..].into());

    assert_eq!(*records.borrow(), [vec![7]]);
    assert!(*disconnect_flag.borrow());
}

#[test]
fn should_disconnect_only_once_idle_without_requests_or_open_streams() {
    let client = Session::new(LIMIT);
    let stream_guard = client.begin_stream();
    let disconnect_during_stream =
        (0..3).any(|_| client.should_disconnect(SWEEP_PERIOD, SWEEP_PERIOD));

    drop(stream_guard);

    let disconnect_after_last_request = client.should_disconnect(SWEEP_PERIOD, SWEEP_PERIOD);
    let disconnect_after_one_idle_period = client.should_disconnect(SWEEP_PERIOD, SWEEP_PERIOD);
    let disconnect_after_idle_timeout = client.should_disconnect(SWEEP_PERIOD, SWEEP_PERIOD);

    assert!(!disconnect_during_stream);
    assert!(!disconnect_after_last_request);
    assert!(!disconnect_after_one_idle_period);
    assert!(disconnect_after_idle_timeout);
}

#[test]
fn should_disconnect_once_its_client_is_too_far_behind() {
    let client = Session::new(4);

    client.send(&[1, 2, 3]);

    client.send(&[4, 5]);

    assert!(client.should_disconnect(SWEEP_PERIOD, Duration::MAX));
}

#[test]
fn should_leave_out_of_the_long_poll_what_a_post_delivered() {
    let client = Session::new(LIMIT);

    client.send(&[1]);

    let delivered_bytes = client.deliver_records(0);
    let polled_sequence = LongPollFixture::poll_after(&client, 0);

    client.acknowledge(0);

    let sequence_after_stale_poll = LongPollFixture::poll_after(&client, 0);

    client.rewind_last_batch(0);

    let sequence_after_lost_response = LongPollFixture::poll_after(&client, 0);

    assert_eq!(delivered_bytes.as_deref(), Some(&[2, 1, 1][..]));
    assert_eq!(polled_sequence, 1);
    assert_eq!(sequence_after_stale_poll, 1);
    assert_eq!(sequence_after_lost_response, 0);
}

#[test]
fn should_not_respond_to_a_long_poll_while_a_post_is_handled() {
    let client = Session::new(LIMIT);
    let post_guard = client.begin_post();

    client.send(&[1]);

    let start_time = std::time::Instant::now();

    LongPollFixture::poll_within(&client, 0, WAIT_DURATION);

    let elapsed_during_post = start_time.elapsed();

    drop(post_guard);

    let start_time = std::time::Instant::now();

    LongPollFixture::poll_within(&client, 0, Duration::from_secs(10));

    let elapsed_after_post = start_time.elapsed();

    assert!(elapsed_during_post >= WAIT_DURATION);
    assert!(elapsed_after_post < WAIT_DURATION);
}
