use std::borrow::Cow;
use std::panic::{AssertUnwindSafe, catch_unwind};

use duplex_channel::ChannelOptions;
use duplex_core::{ErrorCode, Requirement};
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Add, Calculator, Log, LogRef};
use duplex_test_support::frames::Frame;
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};
use duplex_transport::Error;

use super::support::CalculatorFixture;
use super::support::codec::units::Length;
use super::support::codec::{AppendLog, MARKER, MarkerCodec, UnwindingLog};
use super::support::validation::ValidationFixture;

#[test]
fn should_preserve_prior_frames_when_a_custom_writer_exceeds_either_limit() {
    let (user, calculator, queue) = MarkerCodec::create_pair_with_options(ChannelOptions {
        max_message: Some(64),
        ..ChannelOptions::default()
    });
    let (logs, record) = Recorder::create();

    calculator.subscribe::<Log>(move |log, _| record(log.text.to_owned()));
    queue.deliver();
    user.send(&CalculatorFixture::create_log("prefix")).unwrap();

    assert_eq!(
        user.send(&CalculatorFixture::create_log(&"a".repeat(128))),
        Err(Error::Rejection(ErrorCode::Overload))
    );
    assert_eq!(
        user.send(&CalculatorFixture::create_log(&"b".repeat(4 * 1024 * 1024))),
        Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::Limit
        ))
    );
    user.send(&CalculatorFixture::create_log("after")).unwrap();
    queue.deliver();
    assert_eq!(*logs.borrow(), ["prefix", "after"]);
}

#[test]
fn should_isolate_a_handwritten_binary_encoder_during_unwind() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let logs = CalculatorFixture::create_log_recorder(&calculator);

    user.send(&CalculatorFixture::create_log("prefix")).unwrap();

    let panic =
        catch_unwind(AssertUnwindSafe(|| user.send(&UnwindingLog(user.clone())))).unwrap_err();

    assert_eq!(panic.downcast_ref::<&str>(), Some(&"binary encoder failed"));

    user.send(&CalculatorFixture::create_log("after")).unwrap();
    queue.deliver();
    assert_eq!(*logs.borrow(), ["prefix", "nested", "after"]);
}

#[test]
fn should_report_the_import_error_after_an_earlier_field_exceeds_the_frame_limit() {
    let (user, calculator, queue) =
        Memory::create_connected_pair_with_options::<User, Calculator>(ChannelOptions {
            max_message: Some(14),
            ..ChannelOptions::default()
        });
    let logs = CalculatorFixture::create_log_recorder(&calculator);

    user.send(&CalculatorFixture::create_log("prefix")).unwrap();
    assert_eq!(
        user.send(&AppendLog(user.clone(), Length::Unavailable)),
        Err(Error::Unavailable)
    );
    user.send(&CalculatorFixture::create_log("after")).unwrap();
    queue.deliver();
    assert_eq!(*logs.borrow(), ["prefix", "nested", "after"]);
}

#[test]
fn should_isolate_imported_encoders_on_error_and_unwind_after_reentry() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let logs = CalculatorFixture::create_log_recorder(&calculator);

    user.send(&CalculatorFixture::create_log("prefix")).unwrap();
    assert_eq!(
        user.send(&AppendLog(user.clone(), Length::Unavailable)),
        Err(Error::Unavailable)
    );
    user.send(&CalculatorFixture::create_log("middle")).unwrap();

    let panic = catch_unwind(AssertUnwindSafe(|| {
        user.send(&AppendLog(user.clone(), Length::Panic))
    }))
    .unwrap_err();

    assert_eq!(panic.downcast_ref::<&str>(), Some(&"import failed"));
    user.send(&CalculatorFixture::create_log("after")).unwrap();
    queue.deliver();
    assert_eq!(
        *logs.borrow(),
        ["prefix", "nested", "middle", "nested", "after"]
    );
}

#[test]
fn should_respond_over_channels_of_a_codec_other_than_binary() {
    let (user, calculator, queue) = MarkerCodec::create_pair();

    calculator.handle(|message: Add, responder, _| responder.respond(message.a + message.b));
    queue.deliver();

    let reply = user.send(&calculator_client::Add { a: 20, b: 22 }).unwrap();

    queue.deliver();

    assert_eq!(Executor::poll_ready_output(reply), Ok(42));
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
    let (texts, record) = Recorder::create();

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
