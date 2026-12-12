use std::borrow::Cow;

use duplex_core::{Error, ErrorCode};
use duplex_test_support::create_recorder;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_provider::{Add, Log, LogRef};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::poll_ready_output;

use super::support::codec::{MARKER, MarkerCodec};

#[test]
fn should_respond_over_channels_of_a_codec_other_than_binary() {
    let (user, calculator, queue) = MarkerCodec::create_pair();

    calculator.handle(|message: Add, responder, _| responder.respond(message.a + message.b));
    queue.deliver();

    let reply = user.send(&calculator_client::Add { a: 20, b: 22 }).unwrap();

    queue.deliver();

    assert_eq!(poll_ready_output(reply), Ok(42));
}

#[test]
fn should_write_payloads_with_the_codec_of_their_channel() {
    let (user, _calculator, queue) = MarkerCodec::create_pair();

    queue.deliver();

    let _reply = user.send(&calculator_client::Add { a: 1, b: 2 }).unwrap();

    let bodies: Vec<Vec<u8>> = queue
        .queued_slices()
        .into_iter()
        .flat_map(|slice| slice.frames)
        .filter_map(|frame| match frame {
            Frame::Message { body, .. } => Some(body),
            _ => None,
        })
        .collect();

    assert_eq!(bodies, [vec![MARKER, 2, 4]]);
}

#[test]
fn should_deliver_a_notification_borrowed_from_a_frame_of_another_codec() {
    let (user, calculator, queue) = MarkerCodec::create_pair();
    let (texts, record) = create_recorder();

    calculator.subscribe::<Log>(move |message: LogRef<'_>, _| record(message.text.to_owned()));
    queue.deliver();

    user.send(&calculator_client::Log {
        text: Cow::Borrowed("marked"),
    })
    .unwrap();
    queue.deliver();

    assert_eq!(*texts.borrow(), ["marked"]);
}

#[test]
fn should_refuse_a_client_of_another_codec() {
    let (user, _calculator, queue) = MarkerCodec::create_pair_with_binary_calculator();

    queue.deliver();

    assert_eq!(
        user.send(&calculator_client::Add { a: 20, b: 22 }).err(),
        Some(Error::ChannelEnd(ErrorCode::MalformedMessage))
    );
}
