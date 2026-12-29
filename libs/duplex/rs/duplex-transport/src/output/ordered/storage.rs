mod capacity;
mod encoding;
mod frame;

pub(in crate::output) use capacity::MAX_BUFFERED_BYTES;
use duplex_strategy::{Bundle, OrderedQueues};
use rustc_hash::FxHashMap;
use typecast_binary::BinaryWriter;

use super::aliases::LocalAliasRegistry;
use super::outbox::{Outbox, OutboxKey};
use crate::definition::Role;
use crate::frame::Route;

pub(super) struct QueueView<'a>(&'a [Outbox]);

impl OrderedQueues for QueueView<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn front_bundle(&self, outbox: usize) -> Option<Bundle> {
        self.0.get(outbox)?.front_bundle()
    }

    fn single_bundle(&self, outbox: usize) -> Option<Bundle> {
        self.0.get(outbox)?.single_bundle()
    }

    fn visit_bundles(&self, outbox: usize, visit: &mut dyn FnMut(Bundle) -> bool) {
        if let Some(outbox) = self.0.get(outbox) {
            outbox.visit_bundles(visit);
        }
    }

    fn pending_bytes(&self, outbox: usize) -> usize {
        self.0.get(outbox).map_or(0, Outbox::pending_bytes)
    }

    fn is_fragmenting(&self, outbox: usize) -> bool {
        self.0
            .get(outbox)
            .is_some_and(|outbox| outbox.next_fragment_start().is_some())
    }
}

#[derive(Default)]
pub(in crate::output) struct OrderedStorage {
    outboxes: Vec<Outbox>,
    index: FxHashMap<OutboxKey, usize>,
    last: Option<(OutboxKey, usize)>,
    ready: Vec<usize>,
    pending_bytes: usize,
    encoder_depth: usize,
    reserved_bytes: usize,
    eligible: bool,
    has_staged_stream: bool,
    header: BinaryWriter,
    aliases: LocalAliasRegistry,
    reserved_header: usize,
}

impl OrderedStorage {
    pub(in crate::output) fn with_reserved_header(reserved_header: usize) -> Self {
        Self {
            reserved_header,
            ..Self::default()
        }
    }

    pub(in crate::output) fn release_alias(&mut self, route: Route) {
        self.aliases.release(route);
    }

    #[cold]
    fn add_ready(ready: &mut Vec<usize>, index: usize) {
        ready.push(index);
    }

    pub(in crate::output) fn has_ready_output(&self) -> bool {
        !self.is_empty() || self.eligible
    }

    pub(in crate::output) fn progress(&self, route: Route) -> (u64, usize, bool) {
        let key = OutboxKey {
            role: route.from,
            channel: route.channel,
        };

        self.index
            .get(&key)
            .map_or((0, 0, false), |&index| self.outboxes[index].progress())
    }

    pub(in crate::output) fn is_empty(&self) -> bool {
        self.pending_bytes == 0
    }

    pub(in crate::output) fn has_output(&self, role: Role, channel: u32) -> bool {
        self.index
            .get(&OutboxKey { role, channel })
            .is_some_and(|&index| self.outboxes[index].has_runs())
    }

    pub(super) fn ready(&self) -> &[usize] {
        &self.ready
    }

    pub(super) fn outboxes(&self) -> &[Outbox] {
        &self.outboxes
    }

    pub(super) fn queues(&self) -> QueueView<'_> {
        QueueView(&self.outboxes)
    }

    pub(super) fn first_ready_with_runs(&self) -> Option<usize> {
        self.ready
            .iter()
            .copied()
            .find(|&index| self.outboxes.get(index).is_some_and(Outbox::has_runs))
    }

    pub(super) fn insert_delivery_frames(
        &mut self,
        route: Route,
        bundle: Bundle,
        frames: Vec<Box<[u8]>>,
    ) -> usize {
        let index = self.resolve_outbox(route.from, route.channel);

        self.flush_stream(index);

        let outbox = &mut self.outboxes[index];

        if !outbox.is_ready() {
            Self::add_ready(&mut self.ready, index);
            outbox.set_ready(true);
        }

        self.pending_bytes += outbox.prepend_delivery(route, bundle, frames);

        index
    }

    pub(in crate::output) fn end_flush(&mut self) {
        let outboxes = &mut self.outboxes;

        self.ready.retain(|&index| {
            let outbox = &mut outboxes[index];
            let ready = outbox.has_runs();

            outbox.set_ready(ready);

            ready
        });
    }

    pub(in crate::output) fn clear(&mut self) {
        self.update_delivery(0, false);
        self.outboxes.clear();
        self.index.clear();
        self.last = None;
        self.ready.clear();
        self.pending_bytes = 0;
        self.has_staged_stream = false;
        self.aliases.clear();
    }

    #[inline]
    fn resolve_outbox(&mut self, from: Role, channel: u32) -> usize {
        let key = OutboxKey {
            role: from,
            channel,
        };

        if let Some((last, index)) = self.last
            && last == key
        {
            return index;
        }

        self.find_outbox(key)
    }

    #[cold]
    fn find_outbox(&mut self, key: OutboxKey) -> usize {
        let reserved_header = self.reserved_header;
        let outboxes = &mut self.outboxes;
        let index = *self.index.entry(key).or_insert_with(|| {
            outboxes.push(Outbox::new(key.role, key.channel, reserved_header));

            outboxes.len() - 1
        });

        self.last = Some((key, index));

        index
    }
}
