use std::time::Duration;

use duplex_strategy::{BindingId, FrameId};

use crate::policy::PendingUpdate;

pub(super) struct Slot {
    pub(super) revision: FrameId,
    pub(super) binding: BindingId,
    pub(super) key: u32,
    pub(super) bytes: usize,
    pub(super) expires: Duration,
    pub(super) eligible: bool,
    pub(super) leaf: usize,
}

impl Slot {
    pub(super) fn describe(&self, now: Duration) -> Option<PendingUpdate> {
        (self.expires > now).then_some(PendingUpdate {
            handle: self.revision,
            bytes: self.bytes,
            eligible: self.eligible,
        })
    }

    pub(super) fn replace(&mut self, revision: FrameId, bytes: usize, expires: Duration) {
        self.revision = revision;
        self.bytes = bytes;
        self.expires = expires;
    }
}
