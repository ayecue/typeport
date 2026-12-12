use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Driver};
use duplex_driver_memory::MemoryDriver;
use duplex_scheduler::{Clock, TokioScheduler};
use duplex_test_support::Memory;
use duplex_test_support::fixtures::calculator_client::User;
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::fixtures::{Adder, calculator_client};
use duplex_test_support::future::poll_ready_output;
use duplex_test_support::local::run_local;

#[test]
fn should_carry_messages_between_the_two_ends_of_a_pair_on_another_transports_scheduler() {
    let (host, _remote, queue) = Memory::create_transports();
    let (first, second) = MemoryDriver::create_pair(host.driver().scheduler().clone());
    let user = Channel::<User, _>::new(&first, ChannelOptions::default());
    let calculator = Channel::<Calculator, _>::new(&second, ChannelOptions::default());

    Adder.attach(&calculator);

    let add_response = user
        .send(&calculator_client::Add { a: 4, b: 5 })
        .expect("the request is sent");

    queue.run_tasks();
    assert_eq!(poll_ready_output(add_response), Ok(9));

    drop(user);
    drop(first);
    queue.run_tasks();
    assert_eq!(calculator.connection(), None);
}

#[test]
fn should_take_the_time_of_its_scheduler() {
    let (host, _remote, queue) = Memory::create_transports();
    let (first, _second) = MemoryDriver::create_pair(host.driver().scheduler().clone());
    let start = first.driver().scheduler().now();

    queue.advance(Duration::from_secs(3));
    assert_eq!(
        first
            .driver()
            .scheduler()
            .now()
            .checked_sub(start)
            .expect("the time goes forward"),
        Duration::from_secs(3)
    );
}

#[test]
fn should_carry_messages_between_the_two_ends_of_a_pair_on_tokio() {
    run_local(async {
        let (first, second) = MemoryDriver::create_pair(TokioScheduler::new());
        let user = Channel::<User, _>::new(&first, ChannelOptions::default());
        let calculator = Channel::<Calculator, _>::new(&second, ChannelOptions::default());

        Adder.attach(&calculator);

        let sum = user
            .send(&calculator_client::Add { a: 20, b: 22 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(42));

        drop(user);
        drop(first);
        tokio::time::timeout(Duration::from_secs(5), async {
            while calculator.connection().is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the other end loses its connection");
    });
}
