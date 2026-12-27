use std::time::Duration;

use super::slot::Slot;

/// During a partial flush each slot has a leaf. Internal nodes store the
/// earlier of their two children, so a change only affects one path to the root.
pub(super) struct DeadlineIndex {
    times: Vec<Duration>,
    available: Vec<usize>,
    eligible: usize,
}

impl DeadlineIndex {
    pub(super) fn build<'a>(
        slots: impl ExactSizeIterator<Item = &'a mut Slot>,
        deadline: impl Fn(&Slot) -> Duration,
    ) -> Self {
        // Grow geometrically when new keys arrive faster than the flush drains them.
        let first = (slots.len() + 1).next_power_of_two();
        let available = (first + slots.len()..2 * first).collect();
        let mut times = vec![Duration::MAX; 2 * first];
        let mut eligible = 0;

        for (index, slot) in slots.enumerate() {
            slot.leaf = first + index;
            times[slot.leaf] = deadline(slot);
            eligible += usize::from(slot.eligible);
        }

        for index in (1..first).rev() {
            times[index] = times[2 * index].min(times[2 * index + 1]);
        }

        Self {
            times,
            available,
            eligible,
        }
    }

    pub(super) fn earliest(&self) -> Duration {
        self.times[1]
    }

    pub(super) fn is_ready(&self) -> bool {
        self.eligible > 0
    }

    pub(super) fn insert(&mut self, slot: &mut Slot, deadline: Duration) -> bool {
        let Some(leaf) = self.available.pop() else {
            return false;
        };

        slot.leaf = leaf;
        self.update(leaf, deadline);

        true
    }

    pub(super) fn remove_eligible(&mut self, slot: &Slot) {
        self.update(slot.leaf, Duration::MAX);
        self.available.push(slot.leaf);
        self.eligible -= 1;
    }

    pub(super) fn update(&mut self, mut index: usize, mut deadline: Duration) {
        while self.times[index] != deadline {
            self.times[index] = deadline;
            index /= 2;
            if index == 0 {
                break;
            }

            deadline = self.times[2 * index].min(self.times[2 * index + 1]);
        }
    }
}
