use std::time::Duration;

use duplex_core::Channel;
use duplex_driver_memory::MemoryDriver;
use duplex_scheduler::TokioScheduler;
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::run_local;

use crate::support::panic::{ZeroPanic, create_short_health_check, request_sum};

#[test]
fn should_dispatch_the_work_queued_behind_a_handler_that_panics_on_tokio() {
    run_local(async {
        let (near, far) = MemoryDriver::create_pair(TokioScheduler::new());
        let user = Channel::<User, _>::new(&near, create_short_health_check());
        let calculator = Channel::<Calculator, _>::new(&far, create_short_health_check());

        ZeroPanic.attach(&calculator);
        assert_eq!(request_sum(&user, 2, 3).await, Ok(Ok(5)));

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
        assert_eq!(request_sum(&user, 6, 7).await, Ok(Ok(13)));
    });
}

#[test]
fn should_dispatch_the_messages_after_a_handler_panics_on_tokio() {
    run_local(async {
        let (near, far) = MemoryDriver::create_pair(TokioScheduler::new());
        let user = Channel::<User, _>::new(&near, create_short_health_check());
        let calculator = Channel::<Calculator, _>::new(&far, create_short_health_check());

        ZeroPanic.attach(&calculator);

        let panic_result = request_sum(&user, 1, -1).await;
        let later_sum = request_sum(&user, 4, 5).await;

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
    run_local(async {
        let (near, far) = MemoryDriver::create_pair(TokioScheduler::new());
        let user = Channel::<User, _>::new(&near, create_short_health_check());
        let calculator = Channel::<Calculator, _>::new(&far, create_short_health_check());
        let (other_near, other_far) = MemoryDriver::create_pair(TokioScheduler::new());
        let other_user = Channel::<User, _>::new(&other_near, create_short_health_check());
        let other_calculator =
            Channel::<Calculator, _>::new(&other_far, create_short_health_check());

        ZeroPanic.attach(&calculator);
        ZeroPanic.attach(&other_calculator);
        assert_eq!(request_sum(&other_user, 1, 2).await, Ok(Ok(3)));

        let panic_result = request_sum(&user, 1, -1).await;

        assert!(matches!(panic_result, Ok(Err(_))), "{panic_result:?}");
        assert_eq!(request_sum(&other_user, 4, 5).await, Ok(Ok(9)));
    });
}
