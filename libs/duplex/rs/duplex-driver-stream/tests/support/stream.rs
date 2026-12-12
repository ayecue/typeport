use std::time::Duration;

use duplex_core::{Channel, ChannelOptions, Transport};
use duplex_driver_stream::StreamDriver;
use duplex_test_support::fixtures::calculator_provider::CalculatorRouter;
use duplex_test_support::fixtures::{Adder, calculator_client, calculator_provider};

pub const STREAM_BYTES: usize = 1024;

pub const SETTLE_DELAY: Duration = Duration::from_millis(20);

pub fn create_transports() -> (Transport<StreamDriver>, Transport<StreamDriver>) {
    let (near, far) = tokio::io::duplex(STREAM_BYTES);
    let (near_reader, near_writer) = tokio::io::split(near);
    let (far_reader, far_writer) = tokio::io::split(far);

    (
        StreamDriver::create_transport(near_reader, near_writer),
        StreamDriver::create_transport(far_reader, far_writer),
    )
}

pub fn create_pair() -> (
    Channel<calculator_client::User, StreamDriver>,
    Channel<calculator_provider::Calculator, StreamDriver>,
) {
    let (near, far) = create_transports();
    let user = Channel::new(&near, ChannelOptions::without_health_checks());
    let calculator = Channel::new(&far, ChannelOptions::without_health_checks());

    Adder.attach(&calculator);

    (user, calculator)
}
