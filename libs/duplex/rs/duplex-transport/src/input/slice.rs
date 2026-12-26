use std::ops::Range;
use std::rc::Rc;

use duplex_core::ConnectionId;

use crate::endpoint::{Endpoint, EndpointTable};
use crate::frame::Route;

pub struct Inbound<'b> {
    pub batch: &'b Rc<[u8]>,
    pub frames: Range<usize>,
    pub connection: Option<ConnectionId>,
    pub core: u8,
}

pub(super) struct SliceRouter<'b> {
    groups: Vec<(Rc<dyn Endpoint>, Vec<Inbound<'b>>)>,
}

impl<'b> SliceRouter<'b> {
    pub(super) fn new() -> Self {
        Self { groups: Vec::new() }
    }

    pub(super) fn deliver(
        &mut self,
        endpoints: &EndpointTable,
        route: Route,
        inbound: Inbound<'b>,
        transport: &crate::state::TransportState<impl crate::Driver>,
    ) {
        let Some(endpoint) = endpoints
            .find(route.channel, route.from.opposite())
            .filter(|endpoint| endpoint.is_routable())
        else {
            transport.record(|| crate::TransportFact::UnroutedSlice);

            return;
        };

        if !endpoint.requires_grouped_slices() {
            endpoint.receive(inbound);
        } else if let Some((_, group)) = self
            .groups
            .iter_mut()
            .find(|(other, _)| Rc::ptr_eq(other, &endpoint))
        {
            group.push(inbound);
        } else {
            self.groups.push((endpoint, vec![inbound]));
        }
    }

    pub(super) fn finish(self, has_ended: impl Fn() -> bool) {
        for (endpoint, group) in self.groups {
            if has_ended() {
                break;
            }

            endpoint.receive_slices(&group);
        }
    }
}
