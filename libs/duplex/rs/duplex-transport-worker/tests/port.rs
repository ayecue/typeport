use std::time::Duration;

use duplex_channel::ChannelOptions;
use duplex_client::Client;
use duplex_client_driver_worker::ClientWorker;
use duplex_core::Capabilities;
use duplex_local_messaging::Port;
use duplex_provider::Provider;
use duplex_provider_driver_worker::ProviderWorker;
use duplex_test_support::fixtures::Adder;
use duplex_test_support::fixtures::calculator_client::{Add, User};
use duplex_test_support::fixtures::calculator_provider::{Calculator, CalculatorRouter};
use duplex_test_support::local::LocalRuntime;
use duplex_transport::{Driver, TransportOptions};
use duplex_transport_worker::PortDriver;
use tokio::time::timeout;

#[test]
fn should_limit_a_port_to_the_roles_of_its_attachment() {
    let client = PortDriver::<ClientWorker>::CAPABILITIES;
    let provider = PortDriver::<ProviderWorker>::CAPABILITIES;

    assert_eq!(client, Capabilities::CLIENT.with(Capabilities::PERSISTENT));
    assert_eq!(
        provider,
        Capabilities::PROVIDER.with(Capabilities::PERSISTENT)
    );
}

#[test]
fn should_connect_directly_over_native_ports() {
    LocalRuntime::run(async {
        let (first, second) = Port::create_pair();
        let client = ClientWorker::prepare_port(first, TransportOptions::default());
        let provider = ProviderWorker::prepare_port(second, TransportOptions::default());
        let user = Client::<User, _>::new(client.transport(), ChannelOptions::default())
            .connect()
            .unwrap();
        let mut calculator =
            Provider::<Calculator, _>::new(provider.transport(), ChannelOptions::default());

        Adder.attach(&mut calculator);

        let _calculator = calculator.listen().unwrap();
        let _client = client.start().unwrap();
        let _provider = provider.start().unwrap();
        let sum = user.send(&Add { a: 20, b: 22 }).unwrap();

        assert_eq!(timeout(Duration::from_secs(5), sum).await.unwrap(), Ok(42));
    });
}
