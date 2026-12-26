use std::cell::RefCell;

use typecast_stream::Record;

use super::slice::SliceRouter;
use super::{Inbound, ReadPressure, RemoteAliasTable};
use crate::driver::Driver;
use crate::endpoint::EndpointTable;
use crate::frame::BatchReader;
use crate::hub::HubState;

#[derive(Default)]
pub(crate) struct BatchInput {
    remote_aliases: RefCell<RemoteAliasTable>,
    pressure: ReadPressure,
}

impl BatchInput {
    pub(crate) fn is_paused(&self) -> bool {
        self.pressure.is_paused()
    }

    pub(crate) fn pause_reads<D: Driver>(&self, driver: &D) {
        self.pressure.pause(driver);
    }

    pub(crate) fn resume_reads<D: Driver>(&self, driver: &D) {
        self.pressure.resume(driver);
    }

    pub(crate) fn clear_aliases(&self) {
        self.remote_aliases.borrow_mut().clear();
    }

    pub(crate) fn receive(
        &self,
        batch: &Record,
        endpoints: &EndpointTable,
        hub: &HubState,
        transport: &crate::state::TransportState<impl Driver>,
    ) {
        if transport.reason().is_some() {
            return;
        }

        let offset = batch.range().start;
        let Ok(slices) = BatchReader::new(batch.as_slice()) else {
            transport.record(|| crate::TransportFact::InvalidBatch);

            return;
        };
        let batch = batch.buffer();
        let core = slices.core();

        let _depth = hub.enter_cycle();

        let mut router = SliceRouter::new();

        for slice in slices {
            if transport.reason().is_some() {
                break;
            }

            let Ok(slice) = slice else {
                transport.record(|| crate::TransportFact::InvalidBatch);
                break;
            };
            let route = self.remote_aliases.borrow_mut().route(slice.key);
            let Some(route) = route else {
                transport.record(|| crate::TransportFact::UnroutedSlice);
                continue;
            };

            let inbound = Inbound {
                batch,
                frames: slice.frames.start + offset..slice.frames.end + offset,
                connection: route.connection,
                core,
            };

            router.deliver(endpoints, route, inbound, transport);
        }

        router.finish(|| transport.reason().is_some());

        hub.process_read_batch();
    }
}
