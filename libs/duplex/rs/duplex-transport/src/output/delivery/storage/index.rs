use duplex_strategy::FrameId;
use rustc_hash::FxHashMap;

use super::StoredFrame;
use crate::frame::Route;

#[derive(Default)]
pub(in crate::output::delivery) struct Storage {
    frames: FxHashMap<FrameId, StoredFrame>,
    bytes: usize,
}

impl Storage {
    pub(in crate::output::delivery) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(in crate::output::delivery) fn has_frames(&self, owner: usize) -> bool {
        self.frames
            .values()
            .any(|frame| frame.binding.owner == owner)
    }

    pub(in crate::output::delivery) fn find(&self, id: FrameId) -> Option<&StoredFrame> {
        self.frames.get(&id)
    }

    pub(in crate::output::delivery) fn find_mut(
        &mut self,
        id: FrameId,
    ) -> Option<&mut StoredFrame> {
        self.frames.get_mut(&id)
    }

    pub(in crate::output::delivery) fn insert(&mut self, id: FrameId, frame: StoredFrame) {
        self.bytes += frame.bytes.len();
        self.frames.insert(id, frame);
    }

    pub(in crate::output::delivery) fn remove(&mut self, id: FrameId) -> Option<StoredFrame> {
        let frame = self.frames.remove(&id)?;

        self.bytes -= frame.bytes.len();

        Some(frame)
    }

    pub(in crate::output::delivery) fn release_route(&mut self, route: Route) {
        self.frames.retain(|_, frame| {
            if frame.route != route {
                return true;
            }

            self.bytes -= frame.bytes.len();

            false
        });
    }

    pub(in crate::output::delivery) fn clear(&mut self) {
        self.frames.clear();
        self.bytes = 0;
    }

    pub(in crate::output::delivery) fn advance_ordered_end(&mut self, route: Route, size: u64) {
        for frame in self.frames.values_mut() {
            if frame.route == route
                && let Some(end) = &mut frame.ordered_end
            {
                *end += size;
            }
        }
    }
}
