use std::collections::VecDeque;

use duplex_strategy::{Bundle, OrderedQueues};

pub const FIRST: Bundle = Bundle::Key(1);
pub const SECOND: Bundle = Bundle::Key(2);

pub struct MetadataOutbox {
    bundles: VecDeque<(Bundle, usize)>,
}

impl MetadataOutbox {
    pub fn with_frames(frames: &[(Bundle, usize)]) -> Self {
        Self {
            bundles: frames.iter().copied().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bundles.is_empty()
    }

    pub fn consume_bundle(&mut self, bundle: Bundle) -> usize {
        let mut consumed = 0;

        while self
            .bundles
            .front()
            .is_some_and(|&(head, _)| head == bundle)
        {
            consumed += self.bundles.pop_front().unwrap().1;
        }

        consumed
    }
}

pub struct QueueSet<'a>(pub &'a [MetadataOutbox]);

impl OrderedQueues for QueueSet<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn front_bundle(&self, outbox: usize) -> Option<Bundle> {
        self.0
            .get(outbox)?
            .bundles
            .front()
            .map(|&(bundle, _)| bundle)
    }

    fn single_bundle(&self, outbox: usize) -> Option<Bundle> {
        let bundles = &self.0.get(outbox)?.bundles;
        let first = bundles.front()?.0;

        bundles
            .iter()
            .all(|&(bundle, _)| bundle == first)
            .then_some(first)
    }

    fn visit_bundles(&self, outbox: usize, visit: &mut dyn FnMut(Bundle) -> bool) {
        let Some(outbox) = self.0.get(outbox) else {
            return;
        };

        for &(bundle, _) in &outbox.bundles {
            if !visit(bundle) {
                break;
            }
        }
    }

    fn pending_bytes(&self, outbox: usize) -> usize {
        self.0
            .get(outbox)
            .map_or(0, |outbox| outbox.bundles.iter().map(|&(_, len)| len).sum())
    }

    fn is_fragmenting(&self, _outbox: usize) -> bool {
        false
    }
}
