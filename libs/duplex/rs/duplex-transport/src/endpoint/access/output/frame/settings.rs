use duplex_core::ConnectionId;
use duplex_strategy::Bundle;

use crate::Driver;
use crate::endpoint::EndpointTransport;
use crate::output::FrameTarget;

pub struct FrameSettings {
    pub connection: Option<ConnectionId>,
    pub bundle: Bundle,
    pub minor: u16,
    pub limit: usize,
}

impl FrameSettings {
    pub(in crate::endpoint::access::output) fn into_target(
        self,
        endpoint: &EndpointTransport<impl Driver>,
    ) -> FrameTarget {
        FrameTarget {
            route: endpoint.route(self.connection),
            bundle: self.bundle,
            minor: self.minor,
            limit: self.limit,
        }
    }
}
