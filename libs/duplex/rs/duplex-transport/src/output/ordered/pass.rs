use duplex_core::ConnectionId;
use duplex_strategy::OutboxGrant;
use typecast_binary::BinaryWriter;

use super::policy::{OrderedPolicy, OrderedStrategyFactory};
use super::slice::PlannedSlice;
use super::slicer::RangeSlicer;
use super::{NextBatch, OrderedStorage};
use crate::output::delivery::DeliverySelection;

#[derive(Default)]
pub(in crate::output) struct OrderedPass {
    policy: OrderedPolicy,
    grants: Vec<OutboxGrant>,
    // Ranges refer to the ordered outboxes until commit. A later write
    // can extend a run while the driver waits, but cannot enlarge this record.
    slices: Vec<PlannedSlice<ConnectionId>>,
    direct: bool,
    emitted_in_pass: bool,
    prefer_ordered: bool,
    capacity: Option<crate::RecordCapacity>,
}

impl OrderedPass {
    pub(in crate::output) fn from_factory(factory: Option<&dyn OrderedStrategyFactory>) -> Self {
        Self {
            policy: OrderedPolicy::from_factory(factory),
            ..Self::default()
        }
    }

    pub(in crate::output) fn target_bytes(&self) -> usize {
        self.policy.target_bytes()
    }

    pub(in crate::output) fn flush_threshold(&self, pending_bytes: usize) -> usize {
        self.policy.flush_threshold(pending_bytes)
    }

    pub(in crate::output) fn set_capacity(&mut self, capacity: Option<crate::RecordCapacity>) {
        self.capacity = capacity;
    }

    pub(in crate::output) fn reset(&mut self) {
        self.policy.reset();
        self.grants.clear();
        self.slices.clear();
        self.direct = false;
        self.emitted_in_pass = false;
        self.prefer_ordered = false;
    }

    pub(in crate::output) fn can_select(&self, storage: &OrderedStorage) -> bool {
        self.slices.is_empty() && (!self.prefer_ordered || storage.is_empty())
    }

    #[inline]
    pub(in crate::output) fn begin(&mut self, storage: &mut OrderedStorage) {
        storage.flush_ready_streams();
        if self.slices.is_empty() {
            self.emitted_in_pass = false;
            if self.policy.is_default_batch()
                && let [only] = storage.ready()
                && let Some(slice) =
                    storage.outboxes()[*only].direct_slice(*only, self.policy.target_bytes())
            {
                self.direct = true;
                self.slices.push(slice);
                self.prefer_ordered = false;

                return;
            }

            self.direct = false;
            self.policy.begin(storage.ready(), &storage.queues());
        }
    }

    #[inline]
    pub(in crate::output) fn take_next(
        &mut self,
        storage: &mut OrderedStorage,
        writer: &mut BinaryWriter,
    ) -> NextBatch {
        if self.slices.is_empty() {
            if self.direct {
                self.direct = false;

                return NextBatch::Complete;
            }

            let has_more = self.policy.plan(&storage.queues(), &mut self.grants);

            if has_more {
                RangeSlicer::plan_grants(storage.outboxes(), &self.grants, &mut self.slices);
            }

            if self.slices.is_empty() {
                if !self.emitted_in_pass
                    && let Some(fallback) = storage.first_ready_with_runs()
                {
                    RangeSlicer::plan_delivery_route(
                        storage.outboxes(),
                        fallback,
                        self.policy.target_bytes(),
                        &mut self.slices,
                    );
                }

                if self.slices.is_empty() {
                    return NextBatch::Complete;
                }
            }

            self.prefer_ordered = false;
        }

        self.take(storage, writer)
    }

    pub(in crate::output) fn commit_delivery(
        &mut self,
        storage: &mut OrderedStorage,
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
        self.policy.exclude(index);
        RangeSlicer::plan_delivery_route(
            storage.outboxes(),
            index,
            self.policy.target_bytes(),
            &mut self.slices,
        );

        self.take(storage, writer)
    }

    pub(in crate::output) fn end(storage: &mut OrderedStorage) {
        storage.end_flush();
    }

    fn take(&mut self, storage: &mut OrderedStorage, writer: &mut BinaryWriter) -> NextBatch {
        match storage.commit_slices(&self.slices, writer, self.capacity) {
            Ok(Some(start)) => {
                if !self.direct {
                    self.policy.commit(&storage.queues());
                }

                self.slices.clear();
                self.emitted_in_pass = true;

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
