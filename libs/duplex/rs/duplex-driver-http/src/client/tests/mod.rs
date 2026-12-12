#[path = "support/mod.rs"]
mod support;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use duplex_test_support::create_recorder;
use support::{LIMIT, SWEEP_PERIOD, WAIT_DURATION, poll_after, poll_within};

use super::Client;

#[test]
fn should_hand_what_the_client_posts_to_its_transport_until_it_disconnects() {
    let client = Client::new(LIMIT);
    let (records, record) = create_recorder();
    let disconnect_flag = Rc::new(RefCell::new(false));

    client.connect(
        Box::new(move |batch| record(batch.as_slice().to_vec())),
        Box::new({
            let disconnect_flag = Rc::clone(&disconnect_flag);

            move || *disconnect_flag.borrow_mut() = true
        }),
    );

    client.receive([7][..].into());
    client.disconnect();
    client.receive([8][..].into());

    assert_eq!(*records.borrow(), [vec![7]]);
    assert!(*disconnect_flag.borrow());
}

#[test]
fn should_disconnect_only_once_idle_without_requests_or_open_streams() {
    let client = Client::new(LIMIT);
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
    let client = Client::new(4);

    client.send(&[1, 2, 3]);

    client.send(&[4, 5]);

    assert!(client.should_disconnect(SWEEP_PERIOD, Duration::MAX));
}

#[test]
fn should_leave_out_of_the_long_poll_what_a_post_delivered() {
    let client = Client::new(LIMIT);

    client.send(&[1]);

    let delivered_bytes = client.deliver_records(0);
    let polled_sequence = poll_after(&client, 0);

    client.acknowledge(0);

    let sequence_after_stale_poll = poll_after(&client, 0);

    client.rewind_last_batch(0);

    let sequence_after_lost_response = poll_after(&client, 0);

    assert_eq!(delivered_bytes.as_deref(), Some(&[2, 1, 1][..]));
    assert_eq!(polled_sequence, 1);
    assert_eq!(sequence_after_stale_poll, 1);
    assert_eq!(sequence_after_lost_response, 0);
}

#[test]
fn should_not_respond_to_a_long_poll_while_a_post_is_handled() {
    let client = Client::new(LIMIT);
    let post_guard = client.begin_post();

    client.send(&[1]);

    let start_time = std::time::Instant::now();

    poll_within(&client, 0, WAIT_DURATION);

    let elapsed_during_post = start_time.elapsed();

    drop(post_guard);

    let start_time = std::time::Instant::now();

    poll_within(&client, 0, Duration::from_secs(10));

    let elapsed_after_post = start_time.elapsed();

    assert!(elapsed_during_post >= WAIT_DURATION);
    assert!(elapsed_after_post < WAIT_DURATION);
}
