use duplex_strategy::Selection;

use super::DeliveryRegistry;
use crate::frame::Route;
use crate::output::delivery::DeliverySelection;

impl DeliveryRegistry {
    pub(in crate::output::delivery) fn select_owner(
        &mut self,
        owner: usize,
        budget: usize,
        progress: &impl Fn(Route) -> (u64, usize, bool),
    ) -> Option<DeliverySelection> {
        let strategy = &mut self.strategies[owner];

        if !strategy.is_ready() {
            return None;
        }

        let advance = self.advances[owner].as_mut().filter(|last| last.did_return);
        let deadline = advance.as_ref().and_then(|_| strategy.deadline());
        let mut size = 0;
        let mut batch: Option<DeliverySelection> = None;

        strategy.select(&mut |id| {
            let Some(f) = self.storage.find_mut(id) else {
                return Selection::Blocked;
            };

            if f.binding.owner != owner
                || batch
                    .as_ref()
                    .is_some_and(|s| s.route != f.route || s.bundle != f.binding.bundle)
            {
                return Selection::Blocked;
            }

            let (ordered_offset, ordered_bytes, is_blocked) = progress(f.route);

            if ordered_bytes > 0 || is_blocked {
                if size > 0 {
                    return Selection::Full;
                }

                if f.is_blocked_by_ordered_output(ordered_offset, ordered_bytes) || is_blocked {
                    return Selection::Blocked;
                }
            }

            if batch.as_ref().is_some_and(|s| s.frames.len() >= 1024)
                || (size > 0 && size + f.bytes.len() > budget)
            {
                return Selection::Full;
            }

            let selection = batch.get_or_insert_with(|| DeliverySelection {
                route: f.route,
                bundle: f.binding.bundle,
                frames: Vec::new(),
            });

            size += f.bytes.len();
            selection
                .frames
                .push(self.storage.remove(id).unwrap().bytes);

            Selection::Accepted
        });
        if let Some(delivery) = batch {
            if let Some(last) = advance
                && let Some(due) = strategy.deadline()
                && due <= last.through
            {
                // A partial selection can expose another frame at the same deadline.
                if Some(due) != deadline || self.storage.has_frames(owner) {
                    self.advances[owner] = None;
                } else {
                    last.can_repeat = false;
                }
            }

            return Some(delivery);
        }

        None
    }
}
