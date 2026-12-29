use std::time::Duration;

use duplex_channel::{Channel, ChannelOptions, NextMessage, Responder};
use duplex_core::{HealthCheck, HealthCheckSetting};
use duplex_test_support::fixtures::calculator_client::{self, User};
use duplex_test_support::fixtures::calculator_provider::{Add, CalculatorRouter};
use duplex_transport::{Driver, Error};
use tokio::time::error::Elapsed;

pub struct ZeroPanic;

impl CalculatorRouter for ZeroPanic {
    fn handle_add(&self, request: Add, response: Responder<i64>, _next: NextMessage<Add>) {
        let sum = request.a + request.b;

        assert_ne!(sum, 0, "the handler refuses a sum of zero");
        response.respond(sum);
    }
}

pub struct PanicFixture;

impl PanicFixture {
    pub fn create_short_health_check() -> ChannelOptions {
        ChannelOptions {
            health_check: Some(HealthCheckSetting::On(HealthCheck {
                interval: Duration::from_millis(50),
                unhealthy_threshold: 1,
                close_threshold: 3,
            })),
            ..ChannelOptions::default()
        }
    }

    pub async fn request_sum<D: Driver>(
        user: &Channel<User, D>,
        a: i64,
        b: i64,
    ) -> Result<Result<i64, Error>, Elapsed> {
        let sum = user
            .send(&calculator_client::Add { a, b })
            .expect("the request is sent");

        tokio::time::timeout(Duration::from_secs(1), sum).await
    }
}
