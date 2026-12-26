use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_core::ErrorCode;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, Log, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_transport::Error;
use tokio::time::timeout;

use super::stream::MixedTransport;

pub const DEADLINE: Duration = Duration::from_secs(10);

pub struct PressureFixture;

impl PressureFixture {
    pub async fn saturate(left: &MixedTransport, right: &MixedTransport) {
        let users = [left, right].map(|transport| {
            duplex_client::Client::<User, _>::new(
                transport,
                ChannelOptions::without_health_checks(),
            )
            .connect()
            .unwrap()
        });
        let _providers = [left, right].map(|transport| {
            let mut provider = duplex_provider::Provider::<Calculator, _>::new(
                transport,
                ChannelOptions::without_health_checks(),
            );

            Adder.attach(&mut provider);

            provider.listen().unwrap()
        });
        let request = Add { a: 1, b: 2 };

        for user in &users {
            assert_eq!(user.send(&request).unwrap().await, Ok(3));
        }

        let log = Log {
            text: "x".repeat(3_900_000).into(),
        };
        let replies = users.each_ref().map(|user| {
            let replies = (0..5000)
                .map(|_| user.send(&request).unwrap())
                .collect::<Vec<_>>();

            for _ in 0..5 {
                user.send(&log).unwrap();
            }

            replies
        });

        timeout(DEADLINE, async {
            for (user, responses) in users.iter().zip(replies) {
                let mut successes = 0;

                for response in responses {
                    match response.await {
                        Ok(3) => successes += 1,
                        Err(Error::Rejection(ErrorCode::Overload)) => {}
                        result => panic!("unexpected response: {result:?}"),
                    }
                }

                assert!(successes > 0);
                assert_eq!(user.send(&request).unwrap().await, Ok(3));
            }
        })
        .await
        .expect("bidirectional calls stalled");
    }
}
