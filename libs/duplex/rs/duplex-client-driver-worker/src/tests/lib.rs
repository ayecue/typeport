use duplex_core::{Capabilities, ErrorCode, Role};
use duplex_local_messaging::Port;
use duplex_transport::{CompletionMode, Driver, TransportOptions};

use crate::{ClientWorker, PortDriver, TransportSetup};

#[test]
fn should_prepare_port_driver_with_client_persistent_capabilities() {
    let (first_port, _first_peer) = Port::create_pair();
    let (second_port, _second_peer) = Port::create_pair();

    let prepared =
        ClientWorker::prepare_port(first_port, TransportSetup::new(TransportOptions::default()));
    let transport = prepared.transport().clone();
    let driver = transport.driver();

    assert_eq!(driver.transport_name(), "port");
    assert_eq!(
        <PortDriver<ClientWorker> as Driver>::COMPLETION,
        CompletionMode::Tracked
    );
    assert!(
        <PortDriver<ClientWorker> as Driver>::CAPABILITIES
            .supports(Role::Client, Capabilities::PERSISTENT)
    );
    assert!(
        !<PortDriver<ClientWorker> as Driver>::CAPABILITIES
            .supports(Role::Provider, Capabilities::NONE)
    );
    assert!(driver.is_writable());
    assert_eq!(driver.queued_bytes(), 0);
    assert_eq!(transport.end_reason(), None);

    drop(prepared);
    assert_eq!(transport.end_reason(), Some(ErrorCode::ClosedChannel));

    let second = ClientWorker::prepare_port(second_port, TransportOptions::default());
    let second_transport = second.transport().clone();

    assert_eq!(second_transport.driver().transport_name(), "port");
    assert_eq!(
        <PortDriver<ClientWorker> as Driver>::CAPABILITIES,
        Capabilities::CLIENT.with(Capabilities::PERSISTENT)
    );
}
