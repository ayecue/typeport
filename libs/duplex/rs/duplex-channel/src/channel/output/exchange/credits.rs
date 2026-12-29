use std::collections::BTreeMap;

use duplex_core::definition::FrameKind;

use crate::exchange::store::CreditTarget;

#[derive(Default)]
pub(super) struct CreditTable {
    entries: BTreeMap<(FrameKind, u32), (CreditTarget, u32)>,
}

impl CreditTable {
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn add(&mut self, target: CreditTarget, count: u32) {
        let key = (target.kind, target.exchange_id);
        let (owner, total) = self.entries.entry(key).or_insert((target, 0));

        if *owner != target {
            *owner = target;
            *total = 0;
        }

        *total += count;
    }

    pub(super) fn pop_first(&mut self) -> Option<(CreditTarget, u32)> {
        self.entries.pop_first().map(|(_, grant)| grant)
    }

    pub(super) fn discard(&mut self, kind: FrameKind, exchange_id: u32) {
        self.entries.remove(&(kind, exchange_id));
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }
}
