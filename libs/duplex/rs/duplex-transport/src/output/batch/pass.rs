use duplex_core::ConnectionId;
use duplex_strategy::{OrderedPlanner, PlannedSlice};
use typecast_binary::BinaryWriter;

use super::{BatchStorage, NextBatch};
use crate::DefaultPlanner;
use crate::output::delivery::DeliverySelection;

#[derive(Default)]
pub(in crate::output) struct BatchPass {
    planner: DefaultPlanner,
    // Ranges refer to the ordered outboxes until commit. A later write
    // can extend a run while the driver waits, but cannot enlarge this record.
    slices: Vec<PlannedSlice<ConnectionId>>,
    prefer_ordered: bool,
    capacity: Option<crate::RecordCapacity>,
}

impl BatchPass {
    pub(in crate::output) fn set_capacity(&mut self, capacity: Option<crate::RecordCapacity>) {
        self.capacity = capacity;
    }

    pub(in crate::output) fn can_select(&self, storage: &BatchStorage) -> bool {
        self.slices.is_empty() && (!self.prefer_ordered || storage.is_empty())
    }

    pub(in crate::output) fn begin(&mut self, storage: &BatchStorage) {
        if self.slices.is_empty() {
            self.planner.begin(storage.ready(), storage.outboxes());
        }
    }

    pub(in crate::output) fn take_next(
        &mut self,
        storage: &mut BatchStorage,
        writer: &mut BinaryWriter,
    ) -> NextBatch {
        if self.slices.is_empty() {
            if !self.planner.plan(storage.outboxes(), &mut self.slices) {
                return NextBatch::Complete;
            }

            self.prefer_ordered = false;
        }

        self.take(storage, writer)
    }

    pub(in crate::output) fn commit_delivery(
        &mut self,
        storage: &mut BatchStorage,
        selection: DeliverySelection,
        writer: &mut BinaryWriter,
    ) -> NextBatch {
        let DeliverySelection {
            route,
            bundle,
            frames,
        } = selection;
        let index = storage.insert_delivery_frames(route, bundle, frames);

        self.prefer_ordered = true;
        self.planner
            .plan_route(index, storage.outboxes(), &mut self.slices);

        self.take(storage, writer)
    }

    pub(in crate::output) fn end(storage: &mut BatchStorage) {
        storage.end_flush();
    }

    fn take(&mut self, storage: &mut BatchStorage, writer: &mut BinaryWriter) -> NextBatch {
        match storage.commit_slices(&self.slices, writer, self.capacity) {
            Ok(Some(start)) => {
                self.planner.commit(storage.outboxes());
                self.slices.clear();

                NextBatch::Ready { start }
            }
            Ok(None) => NextBatch::WaitForCapacity,
            Err(_) => NextBatch::Failure,
        }
    }
}

#[cfg(test)]
#[path = "tests/pass.rs"]
mod tests;
