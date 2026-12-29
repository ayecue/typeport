use std::time::Duration;

use duplex_scheduler::TokioScheduler;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;

use crate::support::local::Local;
use crate::support::panic::{PanicFixture, ZeroPanic};

#[test]
fn should_dispatch_the_work_queued_behind_a_handler_that_panics_on_tokio() {
    LocalRuntime::run(async {
        let (near, far) = Local::create_pair(TokioScheduler::new());
        let user =
            duplex_client::Client::<User, _>::new(&near, PanicFixture::create_short_health_check())
                .connect()
                .unwrap();
        let mut calculator = duplex_provider::Provider::<Calculator, _>::new(
            &far,
            PanicFixture::create_short_health_check(),
        );

        ZeroPanic.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();

        assert_eq!(PanicFixture::request_sum(&user, 2, 3).await, Ok(Ok(5)));

        let panic_result = user
            .send(&calculator_client::Add { a: 1, b: -1 })
            .expect("the request is sent");
        let next_sum = user
            .send(&calculator_client::Add { a: 4, b: 5 })
            .expect("the request is sent");

        assert!(
            panic_result.await.is_err(),
            "the panicking handler drops its responder"
        );
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1), next_sum).await,
            Ok(Ok(9)),
            "the message of the same batch behind the panic is dispatched"
        );
        assert_eq!(PanicFixture::request_sum(&user, 6, 7).await, Ok(Ok(13)));
    });
}

#[test]
fn should_dispatch_the_messages_after_a_handler_panics_on_tokio() {
    LocalRuntime::run(async {
        let (near, far) = Local::create_pair(TokioScheduler::new());
        let user =
            duplex_client::Client::<User, _>::new(&near, PanicFixture::create_short_health_check())
                .connect()
                .unwrap();
        let mut calculator = duplex_provider::Provider::<Calculator, _>::new(
            &far,
            PanicFixture::create_short_health_check(),
        );

        ZeroPanic.attach(&mut calculator);

        let calculator = calculator.listen().unwrap();

        let panic_result = PanicFixture::request_sum(&user, 1, -1).await;
        let later_sum = PanicFixture::request_sum(&user, 4, 5).await;

        assert_eq!(
            later_sum,
            Ok(Ok(9)),
            "after the panic ({panic_result:?}), the user's connection is {:?} and the calculator's {:?}",
            user.connection(),
            calculator.connection(),
        );
    });
}

#[test]
fn should_dispatch_on_another_transport_of_the_thread_after_a_handler_panics_on_tokio() {
    LocalRuntime::run(async {
        let (near, far) = Local::create_pair(TokioScheduler::new());
        let user =
            duplex_client::Client::<User, _>::new(&near, PanicFixture::create_short_health_check())
                .connect()
                .unwrap();
        let mut calculator = duplex_provider::Provider::<Calculator, _>::new(
            &far,
            PanicFixture::create_short_health_check(),
        );
        let (other_near, other_far) = Local::create_pair(TokioScheduler::new());
        let other_user = duplex_client::Client::<User, _>::new(
            &other_near,
            PanicFixture::create_short_health_check(),
        )
        .connect()
        .unwrap();
        let mut other_calculator = duplex_provider::Provider::<Calculator, _>::new(
            &other_far,
            PanicFixture::create_short_health_check(),
        );

        ZeroPanic.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();

        ZeroPanic.attach(&mut other_calculator);

        let _other_calculator = other_calculator.listen().unwrap();

        assert_eq!(
            PanicFixture::request_sum(&other_user, 1, 2).await,
            Ok(Ok(3))
        );

        let panic_result = PanicFixture::request_sum(&user, 1, -1).await;

        assert!(matches!(panic_result, Ok(Err(_))), "{panic_result:?}");
        assert_eq!(
            PanicFixture::request_sum(&other_user, 4, 5).await,
            Ok(Ok(9))
        );
    });
}
