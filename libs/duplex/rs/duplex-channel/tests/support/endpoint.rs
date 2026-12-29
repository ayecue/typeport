use std::rc::Rc;

use duplex_core::{ConnectionId, ErrorCode, Role};
use duplex_transport::endpoint::{
    Endpoint, EndpointTransport, FrameSettings, Inbound, WeakEndpoint,
};
use duplex_transport::{Bundle, Transport, TransportOptions};

use super::CHANNEL;
use super::preparation::StartupDriver;

pub struct TestEndpoint(pub Rc<WeakEndpoint<StartupDriver>>);

impl TestEndpoint {
    pub fn start() -> Transport<StartupDriver> {
        Transport::prepare(StartupDriver::default(), TransportOptions::new())
            .start()
            .unwrap()
    }

    pub fn attach(
        transport: &Transport<StartupDriver>,
    ) -> (EndpointTransport<StartupDriver>, Rc<Self>) {
        transport
            .attach_endpoint(CHANNEL, Role::Client, Self::create)
            .unwrap()
    }

    pub fn create(handle: Rc<WeakEndpoint<StartupDriver>>) -> Rc<Self> {
        assert!(handle.upgrade().is_none());

        Rc::new(Self(handle))
    }

    pub fn settings() -> FrameSettings {
        FrameSettings {
            connection: Some(ConnectionId::FIRST),
            bundle: Bundle::Common,
            minor: 0,
            limit: 128,
        }
    }
}

impl Endpoint for TestEndpoint {
    fn receive(self: Rc<Self>, _: Inbound<'_>) {}

    fn handle_disconnect(&self, _: ErrorCode) {}

    fn close(&self, _: ErrorCode) {}
}
