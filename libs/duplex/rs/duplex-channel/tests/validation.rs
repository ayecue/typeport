use std::cell::RefCell;
use std::rc::Rc;

use duplex_channel::{ChannelOptions, IncomingStream, Limits};
use duplex_core::Requirement;
use duplex_test_support::fixtures::calculator_client;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, Count, Log, Sum};
use duplex_test_support::future::Executor;
use duplex_test_support::{Memory, Recorder};

use crate::support::CalculatorFixture;
use crate::support::validation::{ValidationFixture, ValidationLog};

#[test]
fn should_resolve_the_route_after_message_validation() {
    let options = ChannelOptions {
        limits: Limits {
            queued_items: 0,
            ..Limits::DEFAULT
        },
        ..ChannelOptions::default()
    };
    let (user, calculator, queue) =
        Memory::create_pair_between::<User, Calculator>(options, ChannelOptions::default());
    let logs = CalculatorFixture::create_log_recorder(&calculator);
    let message = ValidationLog {
        queue: queue.clone(),
        log: CalculatorFixture::create_log("after handshake"),
    };

    assert!(user.connection().is_none());

    let result = user.send(&message);

    assert!(user.connection().is_some());
    assert_eq!(result, Ok(()));
    queue.deliver();
    assert_eq!(*logs.borrow(), ["after handshake"]);
}

#[test]
fn should_fail_a_message_whose_field_breaks_its_requirement_before_sending_it() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let handler_count = ValidationFixture::create_divide_counter(&calculator);
    let send_result = user.send(&ValidationFixture::create_divide(13));

    queue.deliver();
    assert_eq!(
        send_result.err(),
        Some(ValidationFixture::create_validation_error(
            &[2],
            Requirement::Maximum
        ))
    );
    assert_eq!(*handler_count.borrow(), 0);
}

#[test]
fn should_reject_a_field_breaking_its_requirement_that_the_client_didnt_validate() {
    let (user, calculator, queue) = ValidationFixture::create_connected_pair(
        ValidationFixture::create_unvalidated_options(),
        ChannelOptions::default(),
    );
    let handler_count = ValidationFixture::create_divide_counter(&calculator);
    let quotient = user
        .send(&ValidationFixture::create_divide(13))
        .expect("the message is sent");

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(quotient),
        Err(ValidationFixture::create_validation_error(&[2], Requirement::Maximum).cast_failure())
    );
    assert_eq!(*handler_count.borrow(), 0);
}

#[test]
fn should_accept_what_meets_its_requirements() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    ValidationFixture::create_divide_counter(&calculator);

    let quotient = user
        .send(&ValidationFixture::create_divide(12))
        .expect("the message is sent");

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(quotient),
        Ok(calculator_client::Quotient::Exact { value: 2 })
    );
}

#[test]
fn should_reject_a_number_past_its_bounds() {
    let (user, calculator, queue) = ValidationFixture::create_connected_pair(
        ValidationFixture::create_unvalidated_options(),
        ChannelOptions::default(),
    );

    calculator.handle(|_: Count, _responder, _next| {});

    let mut stream = user
        .send(&calculator_client::Count { to: 10_001 })
        .expect("the message is sent");

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(stream.start()),
        Err(ValidationFixture::create_validation_error(
            &[0],
            Requirement::Maximum
        ))
    );
}

#[test]
fn should_name_where_a_nested_value_breaks_its_requirement() {
    let (_user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();

    queue.deliver();

    let errors = [
        calculator.send(&ValidationFixture::create_progress(vec![
            ValidationFixture::create_step("divide"),
            ValidationFixture::create_step("Add"),
        ])),
        calculator.send(&ValidationFixture::create_progress(vec![
            ValidationFixture::create_step(""),
        ])),
        calculator.send(&ValidationFixture::create_progress(vec![
            ValidationFixture::create_step(&"a".repeat(33)),
        ])),
    ];

    assert_eq!(
        errors.map(Result::err),
        [
            Some(ValidationFixture::create_validation_error(
                &[2, 1, 0],
                Requirement::Pattern
            )),
            Some(ValidationFixture::create_validation_error(
                &[2, 0, 0],
                Requirement::MinLength
            )),
            Some(ValidationFixture::create_validation_error(
                &[2, 0, 0],
                Requirement::MaxLength
            )),
        ]
    );
}

#[test]
fn should_leave_what_the_provider_sends_unvalidated_by_the_client() {
    let (user, calculator, queue) = ValidationFixture::create_connected_pair(
        ChannelOptions::default(),
        ValidationFixture::create_unvalidated_options(),
    );
    let (records, record) = Recorder::create();

    user.subscribe::<calculator_client::Progress>(move |progress, _next| {
        record(progress.steps[0].name.to_string());
    });
    calculator
        .send(&ValidationFixture::create_progress(vec![
            ValidationFixture::create_step("Not Validated"),
        ]))
        .expect("the message is sent");
    queue.deliver();
    assert_eq!(*records.borrow(), ["Not Validated"]);
}

#[test]
fn should_fail_a_message_past_its_limit_before_sending_it() {
    let (user, calculator, queue) = Memory::create_connected_pair::<User, Calculator>();
    let log_count = Rc::new(RefCell::new(0));

    calculator.subscribe::<Log>({
        let log_count = Rc::clone(&log_count);

        move |_, _next| *log_count.borrow_mut() += 1
    });

    let text = "x".repeat(4 * 1024 * 1024);
    let send_result = user.send(&calculator_client::Log { text: text.into() });

    queue.deliver();
    assert_eq!(
        send_result,
        Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::Limit
        ))
    );
    assert_eq!(*log_count.borrow(), 0);
}

#[test]
fn should_drop_a_notification_past_its_limit_that_the_client_didnt_validate() {
    let (user, calculator, queue) = ValidationFixture::create_connected_pair(
        ValidationFixture::create_unvalidated_options(),
        ChannelOptions::default(),
    );
    let (records, record) = Recorder::create();

    calculator.subscribe::<Log>(move |log, _next| record(log.text.len()));
    user.send(&calculator_client::Log {
        text: "x".repeat(4 * 1024 * 1024).into(),
    })
    .expect("the message is sent");
    user.send(&calculator_client::Log {
        text: "fits".into(),
    })
    .expect("the message is sent");
    queue.deliver();
    assert_eq!(*records.borrow(), [4]);
}

#[test]
fn should_reject_a_stream_item_past_its_bounds() {
    let (user, calculator, queue) = ValidationFixture::create_connected_pair(
        ValidationFixture::create_unvalidated_options(),
        ChannelOptions::default(),
    );
    let incoming_streams: Rc<RefCell<Vec<IncomingStream<(), i64>>>> = Rc::default();
    let responders = Rc::new(RefCell::new(Vec::new()));

    calculator.handle({
        let (incoming_streams, responders) = (Rc::clone(&incoming_streams), Rc::clone(&responders));

        move |_: Sum, (terms, responder), _next| {
            incoming_streams.borrow_mut().push(terms);
            responders.borrow_mut().push(responder);
        }
    });

    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the message is sent");

    queue.deliver();
    Executor::poll_ready_output(terms.send(&1_000_001)).expect("the term is sent");
    queue.deliver();

    let item_result = Executor::poll_ready_output(incoming_streams.borrow_mut()[0].next());

    queue.deliver();
    assert_eq!(
        item_result,
        Some(Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::Maximum
        )))
    );
    assert_eq!(
        Executor::poll_ready_output(sum),
        Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::Maximum
        ))
    );
}

#[test]
fn should_reject_a_stream_past_the_most_items_it_has() {
    let window = ChannelOptions {
        stream_window: Some(2000),
        ..ValidationFixture::create_unvalidated_options()
    };
    let (user, calculator, queue) =
        ValidationFixture::create_connected_pair(window.clone(), window);

    ValidationFixture::store_sum_exchanges(&calculator);

    let (mut terms, sum) = user
        .send(&calculator_client::Sum {})
        .expect("the message is sent");

    queue.deliver();
    for _ in 0..1001 {
        Executor::poll_ready_output(terms.send(&1)).expect("the term is sent");
    }

    queue.deliver();
    assert_eq!(
        Executor::poll_ready_output(sum),
        Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::MaxLength
        ))
    );
}

#[test]
fn should_fail_an_item_past_the_most_a_stream_has_before_sending_it() {
    let window = ChannelOptions {
        stream_window: Some(2000),
        ..ChannelOptions::default()
    };
    let (user, calculator, queue) =
        ValidationFixture::create_connected_pair(window.clone(), window);

    ValidationFixture::store_sum_exchanges(&calculator);

    let (mut terms, _sum) = user
        .send(&calculator_client::Sum {})
        .expect("the message is sent");

    queue.deliver();
    for _ in 0..1000 {
        Executor::poll_ready_output(terms.send(&1)).expect("the term is sent");
    }

    let limit_result = Executor::poll_ready_output(terms.send(&1));

    assert_eq!(
        limit_result,
        Err(ValidationFixture::create_validation_error(
            &[],
            Requirement::MaxLength
        ))
    );
}
