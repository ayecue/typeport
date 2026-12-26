use duplex_client::{ClientChannel, ClientState};
use duplex_core::ErrorCode;
use duplex_test_support::fixtures::calculator_client::{Add, UserChannel};
use duplex_test_support::future::Executor;
use duplex_transport::Error;

use crate::support::CalculatorFixture;
use crate::support::bindings::BindingFixture;

#[test]
fn should_call_back_through_the_send_traits_of_both_roles_while_a_request_is_pending() {
    let fixture = BindingFixture::connect();
    let mut sum = fixture.user.send_add(&Add { a: 2, b: 3 }).unwrap();

    fixture.queue.deliver();
    assert!(Executor::poll(&mut sum).is_pending());
    assert_eq!(*fixture.calculator_router.logs.borrow(), ["add?"]);

    let addition = fixture
        .calculator_router
        .additions
        .borrow_mut()
        .pop()
        .expect("the calculator received the request");

    assert_eq!(Executor::poll_ready_output(addition.confirmation), Ok(true));
    addition
        .responder
        .respond(addition.request.a + addition.request.b);
    fixture.queue.deliver();
    assert_eq!(Executor::poll_ready_output(sum), Ok(5));
}

#[test]
fn should_keep_the_client_attached_while_its_send_trait_object_exists() {
    let fixture = BindingFixture::connect();
    let channel = fixture.user_router.upgrade().unwrap();

    drop(fixture.user);
    channel
        .send_log(&CalculatorFixture::create_log("retained"))
        .unwrap();
    fixture.queue.deliver();
    assert_eq!(*fixture.calculator_router.logs.borrow(), ["retained"]);
    assert!(fixture.calculator.connection().is_some());

    drop(channel);
    assert!(fixture.user_router.upgrade().is_none());
    fixture.queue.deliver();
    assert!(fixture.calculator.connection().is_none());
}

#[test]
fn should_keep_the_provider_attached_while_its_send_trait_object_exists() {
    let fixture = BindingFixture::connect();
    let channel = fixture.calculator_router.upgrade().unwrap();

    drop(fixture.calculator);
    fixture.queue.deliver();
    assert!(fixture.user.connection().is_some());

    drop(channel);
    assert!(fixture.calculator_router.upgrade().is_none());
    fixture.queue.deliver();
    assert!(fixture.user.connection().is_none());
}

#[test]
fn should_fail_sends_through_a_retained_trait_object_after_close() {
    let fixture = BindingFixture::connect();
    let channel = fixture.user_router.upgrade().unwrap();

    fixture.user.close(ErrorCode::ClosedChannel);
    assert_eq!(
        channel.send_log(&CalculatorFixture::create_log("late")),
        Err(Error::ChannelEnd(ErrorCode::ClosedChannel))
    );
}

#[test]
fn should_restore_the_client_state_from_a_shared_channel() {
    let fixture = BindingFixture::connect();
    let restored = ClientChannel::from(fixture.user.clone().into_channel());

    let ClientState::Active(active) = restored.state() else {
        panic!("the user is connected");
    };

    assert_eq!(Some(active.id()), fixture.user.connection());
    assert_eq!(active.ack(), Some(&()));
}
