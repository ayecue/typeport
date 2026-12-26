use std::collections::BTreeMap;
use std::time::Duration;

use duplex_strategy::{Admission, BindingId, DeliveryError, FrameId, Offer, Selection};
use rustc_hash::FxHashMap;

use super::binding::Binding;
use super::slot::Slot;
use crate::limits::{SnapshotLimits, SnapshotOptions};
use crate::policy::{Proposal, Update};
use crate::stats::SnapshotStats;

/// The pending values in the order in which their keys were first offered.
#[derive(Default)]
pub(crate) struct Store {
    bindings: FxHashMap<BindingId, Binding>,
    slots: BTreeMap<u64, Slot>,
    sequence: u64,
    stats: SnapshotStats,
    deadline: Option<Duration>,
    ready: bool,
}

impl Store {
    pub(crate) fn stats(&self) -> SnapshotStats {
        self.stats
    }

    pub(crate) fn deadline(&self) -> Option<Duration> {
        self.deadline
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }

    pub(crate) fn contains_binding(&self, id: BindingId) -> bool {
        self.bindings.contains_key(&id)
    }

    pub(crate) fn add_binding(&mut self, id: BindingId, options: SnapshotOptions) {
        self.bindings.insert(id, Binding::new(options));
    }

    pub(crate) fn describe(&self, offer: Offer) -> Option<Update> {
        let binding = self.bindings.get(&offer.binding)?;
        let previous = binding
            .keys
            .get(&offer.key)
            .and_then(|position| self.slots[position].describe(offer.now));

        Some(binding.describe(offer, previous))
    }

    pub(crate) fn admit(
        &mut self,
        id: BindingId,
        update: &Update,
        proposal: Proposal,
        limits: SnapshotLimits,
        admission: &mut dyn Admission,
    ) -> Result<(), DeliveryError> {
        let binding = self
            .bindings
            .get_mut(&id)
            .ok_or(DeliveryError::Unavailable)?;
        let position = binding.keys.get(&update.key).copied();
        let replaced_bytes = position.map_or(0, |position| self.slots[&position].bytes);
        let added_keys = usize::from(position.is_none());
        let total_bytes = self.stats.pending_bytes - replaced_bytes + update.bytes;
        let binding_bytes = binding.bytes - replaced_bytes + update.bytes;
        let binding_limits = binding.options.limits;

        if update.bytes > binding_limits.update_bytes
            || !binding_limits.fits(binding.keys.len() + added_keys, binding_bytes)
            || !limits.fits(self.slots.len() + added_keys, total_bytes)
        {
            return Err(DeliveryError::Overload);
        }

        let expires = binding.check_proposal(proposal, update, position.is_some())?;

        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or(DeliveryError::Overload)?;

        let revision = admission.store(update.previous.map(|previous| previous.handle))?;

        if let Some(position) = position {
            self.slots
                .get_mut(&position)
                .unwrap()
                .replace(revision, update.bytes, expires);
            self.stats.replaced += 1;
        } else {
            binding.keys.insert(update.key, self.sequence);
            self.slots.insert(
                self.sequence,
                Slot {
                    revision,
                    binding: id,
                    key: update.key,
                    bytes: update.bytes,
                    expires,
                    eligible: false,
                },
            );
            if let Proposal::Insert { deadline, .. } = proposal {
                binding.deadline = deadline;
            }
        }

        binding.bytes = binding_bytes;
        self.stats.pending_bytes = total_bytes;
        self.stats.pending_keys = self.slots.len();

        let due = binding.deadline.map_or(expires, |tick| tick.min(expires));

        self.deadline = Some(self.deadline.map_or(due, |time| time.min(due)));

        Ok(())
    }

    pub(crate) fn advance(&mut self, now: Duration, discard: &mut dyn FnMut(FrameId)) {
        if self.deadline.is_none_or(|time| time > now) {
            return;
        }

        let expired: Vec<_> = self
            .slots
            .iter()
            .filter_map(|(&position, slot)| (slot.expires <= now).then_some(position))
            .collect();

        for position in expired {
            discard(self.remove(position).revision);
            self.stats.expired += 1;
        }

        for binding in self.bindings.values_mut() {
            if binding.deadline.is_some_and(|tick| tick <= now) {
                binding.mark_eligible(&mut self.slots);
            }
        }

        self.refresh();
    }

    pub(crate) fn flush(&mut self, id: BindingId) {
        if let Some(binding) = self.bindings.get_mut(&id) {
            binding.mark_eligible(&mut self.slots);
            self.refresh();
        }
    }

    pub(crate) fn invalidate(&mut self, id: BindingId, key: u32) -> Option<FrameId> {
        let position = *self.bindings.get(&id)?.keys.get(&key)?;
        let handle = self.remove(position).revision;

        self.stats.invalidated += 1;
        self.refresh();

        Some(handle)
    }

    pub(crate) fn release(&mut self, id: BindingId) {
        if let Some(binding) = self.bindings.remove(&id) {
            for position in binding.keys.values() {
                self.slots.remove(position);
            }

            self.stats.invalidated += binding.keys.len() as u64;
            self.stats.pending_keys -= binding.keys.len();
            self.stats.pending_bytes -= binding.bytes;
            self.refresh();
        }
    }

    pub(crate) fn select(&mut self, include: &mut dyn FnMut(FrameId) -> Selection) {
        let mut selected = Vec::new();

        for (&position, slot) in &self.slots {
            if slot.eligible {
                match include(slot.revision) {
                    Selection::Accepted => selected.push(position),
                    Selection::Blocked => {}
                    Selection::Full => break,
                }
            }
        }

        if !selected.is_empty() {
            for position in selected {
                self.remove(position);
                self.stats.committed += 1;
            }

            self.refresh();
        }
    }

    fn remove(&mut self, position: u64) -> Slot {
        let slot = self.slots.remove(&position).unwrap();
        let binding = self.bindings.get_mut(&slot.binding).unwrap();

        binding.keys.remove(&slot.key);
        binding.bytes -= slot.bytes;
        if binding.keys.is_empty() {
            binding.deadline = None;
        }

        self.stats.pending_bytes -= slot.bytes;
        self.stats.pending_keys -= 1;

        slot
    }

    fn refresh(&mut self) {
        self.ready = self.slots.values().any(|slot| slot.eligible);
        self.deadline = self
            .slots
            .values()
            .map(|slot| slot.expires)
            .chain(
                self.bindings
                    .values()
                    .filter_map(|binding| binding.deadline),
            )
            .min();
    }
}
