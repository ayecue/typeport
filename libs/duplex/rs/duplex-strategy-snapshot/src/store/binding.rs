use std::collections::BTreeMap;
use std::time::Duration;

use duplex_strategy::{DeliveryError, DeliverySubmission};
use rustc_hash::FxHashMap;

use super::slot::Slot;
use crate::limits::SnapshotOptions;
use crate::policy::{PendingUpdate, Proposal, Update};

pub(super) struct Binding {
    pub(super) options: SnapshotOptions,
    pub(super) keys: FxHashMap<u32, u64>,
    pub(super) bytes: usize,
    pub(super) deadline: Option<Duration>,
}

impl Binding {
    pub(super) fn new(options: SnapshotOptions) -> Self {
        Self {
            options,
            keys: FxHashMap::default(),
            bytes: 0,
            deadline: None,
        }
    }

    pub(super) fn next_deadline(&self, expires: Duration) -> Duration {
        self.deadline.map_or(expires, |tick| tick.min(expires))
    }

    pub(super) fn describe(
        &self,
        submission: DeliverySubmission,
        previous: Option<PendingUpdate>,
    ) -> Update {
        Update {
            key: submission.key,
            bytes: submission.bytes,
            now: submission.now,
            previous,
            interval: self.options.interval,
            max_age: self.options.max_age,
            deadline: self.deadline,
        }
    }

    /// Returns when the proposed value expires. An expired key occupies its position until the store advances, and
    /// takes neither an insertion nor a replacement before that.
    pub(super) fn check_proposal(
        &self,
        proposal: Proposal,
        update: &Update,
        occupied: bool,
    ) -> Result<Duration, DeliveryError> {
        let now = update.now;
        let expires = match proposal {
            Proposal::Replace { handle, expires }
                if update
                    .previous
                    .is_some_and(|previous| previous.handle == handle) =>
            {
                expires
            }
            Proposal::Insert { deadline, expires }
                if !occupied && self.accepts_deadline(deadline, now) =>
            {
                expires
            }
            Proposal::Refuse => return Err(DeliveryError::Overload),
            _ => return Err(DeliveryError::Unavailable),
        };

        if expires <= now || expires > now.saturating_add(self.options.max_age) {
            return Err(DeliveryError::Unavailable);
        }

        Ok(expires)
    }

    fn accepts_deadline(&self, deadline: Option<Duration>, now: Duration) -> bool {
        match deadline {
            Some(due) => due >= now && due <= self.deadline.unwrap_or(Duration::MAX),
            None => self.deadline.is_none(),
        }
    }

    pub(super) fn mark_eligible(&mut self, slots: &mut BTreeMap<u64, Slot>) {
        for position in self.keys.values() {
            slots.get_mut(position).unwrap().eligible = true;
        }

        self.deadline = None;
    }
}
