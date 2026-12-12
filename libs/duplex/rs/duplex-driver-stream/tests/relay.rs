use duplex_core::{Channel, ChannelOptions, ErrorCode, Role};
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::{Adder, calculator_client, calculator_provider};
use duplex_test_support::local::run_local;

use crate::support::relay::{CALCULATOR_CHANNEL_ID, spawn_relay};
use crate::support::stream::create_transports;

#[test]
fn should_relay_a_channel_between_two_transports_without_its_protocol() {
    run_local(async {
        let (user_side, client_transport) = create_transports();
        let (provider_transport, calculator_side) = create_transports();
        let calculator_channel = Channel::<calculator_provider::Calculator, _>::new(
            &calculator_side,
            ChannelOptions::without_health_checks(),
        );
        let user_channel = Channel::<calculator_client::User, _>::new(
            &user_side,
            ChannelOptions::without_health_checks(),
        );

        Adder.attach(&calculator_channel);

        let relay_task = spawn_relay(&client_transport, &provider_transport);
        let sum = user_channel
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(sum, Ok(5));
        assert!(client_transport.has_channel(CALCULATOR_CHANNEL_ID, Role::Provider));
        assert!(!client_transport.has_channel(CALCULATOR_CHANNEL_ID, Role::Client));

        relay_task.abort();
    });
}

#[test]
fn should_serve_a_new_client_once_the_relayed_one_closes() {
    run_local(async {
        let (provider_transport, calculator_side) = create_transports();
        let calculator_channel = Channel::<calculator_provider::Calculator, _>::new(
            &calculator_side,
            ChannelOptions::without_health_checks(),
        );

        Adder.attach(&calculator_channel);

        let (first_side, first_client) = create_transports();
        let first_channel = Channel::<calculator_client::User, _>::new(
            &first_side,
            ChannelOptions::without_health_checks(),
        );
        let first_relay = spawn_relay(&first_client, &provider_transport);
        let first_sum = first_channel
            .send(&calculator_client::Add { a: 1, b: 1 })
            .expect("the request is sent")
            .await;

        first_client.close_all(ErrorCode::ClosedChannel);

        let first_close_reason = first_channel.close_event().await;
        let _ = first_relay.await;
        let (second_side, second_client) = create_transports();
        let second_channel = Channel::<calculator_client::User, _>::new(
            &second_side,
            ChannelOptions::without_health_checks(),
        );
        let second_relay = spawn_relay(&second_client, &provider_transport);
        let second_sum = second_channel
            .send(&calculator_client::Add { a: 2, b: 3 })
            .expect("the request is sent")
            .await;

        assert_eq!(
            (first_sum, first_close_reason, second_sum),
            (Ok(2), ErrorCode::ClosedChannel, Ok(5))
        );

        second_relay.abort();
    });
}

#[test]
fn should_relay_a_message_larger_than_a_batch() {
    run_local(async {
        let (user_side, client_transport) = create_transports();
        let (provider_transport, calculator_side) = create_transports();
        let calculator_channel = Channel::<calculator_provider::Calculator, _>::new(
            &calculator_side,
            ChannelOptions::without_health_checks(),
        );
        let user_channel = Channel::<calculator_client::User, _>::new(
            &user_side,
            ChannelOptions::without_health_checks(),
        );
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let sender = std::cell::RefCell::new(Some(sender));

        calculator_channel.subscribe::<calculator_provider::Log<'static>>(move |log, _next| {
            if let Some(sender) = sender.borrow_mut().take() {
                let _ = sender.send(log.text.len());
            }
        });

        let relay_task = spawn_relay(&client_transport, &provider_transport);

        user_channel
            .send(&calculator_client::Log {
                text: "x".repeat(200_000).into(),
            })
            .expect("the message is sent");

        assert_eq!(receiver.await, Ok(200_000));

        relay_task.abort();
    });
}
