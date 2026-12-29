use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_provider::Provider;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use tokio::time::timeout;

use crate::support::pair::PairFixture;
use crate::support::pressure::{DEADLINE, PressureFixture};
use crate::support::relay::RelayFixture;

#[test]
fn should_recover_from_bidirectional_saturation() {
    LocalRuntime::run(async {
        let (left, right) = PairFixture::create_mixed().await;

        PressureFixture::saturate(&left, &right).await;
    });
}

#[test]
fn should_recover_from_relayed_saturation() {
    LocalRuntime::run(async {
        let (left, first) = PairFixture::create_mixed().await;
        let (second, third) = PairFixture::create_mixed().await;
        let (fourth, right) = PairFixture::create_mixed().await;
        let tasks = [
            RelayFixture::spawn(&first, &second),
            RelayFixture::spawn(&second, &first),
            RelayFixture::spawn(&third, &fourth),
            RelayFixture::spawn(&fourth, &third),
        ];

        PressureFixture::saturate(&left, &right).await;
        for task in tasks {
            task.abort();
        }
    });
}

#[test]
fn should_relay_a_channel_without_its_protocol() {
    LocalRuntime::run(async {
        let options = ChannelOptions::without_health_checks();
        let (user_side, client) = PairFixture::create_mixed().await;
        let (provider, calculator_side) = PairFixture::create_mixed().await;
        let mut calculator = Provider::<Calculator, _>::new(&calculator_side, options.clone());

        Adder.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();
        let user = Client::<User, _>::new(&user_side, options)
            .connect()
            .unwrap();
        let relay = RelayFixture::spawn(&client, &provider);
        let sum = user.send(&Add { a: 2, b: 3 }).unwrap();

        assert_eq!(timeout(DEADLINE, sum).await.unwrap(), Ok(5));
        relay.abort();
    });
}
