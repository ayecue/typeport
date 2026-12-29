use duplex_test_support::local::LocalRuntime;

use crate::support::pressure::PressureFixture;
use crate::support::relay::RelayFixture;
use crate::support::stream::StreamFixture;

#[test]
fn should_recover_from_bidirectional_saturation() {
    LocalRuntime::run(async {
        let (left, right) = StreamFixture::create_mixed();

        PressureFixture::saturate(&left, &right).await;
    });
}

#[test]
fn should_recover_from_relayed_saturation() {
    LocalRuntime::run(async {
        let (left, first) = StreamFixture::create_mixed();
        let (second, third) = StreamFixture::create_mixed();
        let (fourth, right) = StreamFixture::create_mixed();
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
