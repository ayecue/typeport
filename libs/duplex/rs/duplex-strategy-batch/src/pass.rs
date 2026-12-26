use std::collections::hash_map::Entry;

use duplex_strategy::{Bundle, OrderedFrames};
use rustc_hash::FxHashMap;

pub(crate) enum Group {
    Single(Bundle, usize),
    Shared(Bundle, Vec<usize>),
}

/// The order in which a flush sends bundles. An interrupted pass resumes at its next bundle.
#[derive(Default)]
pub(crate) struct BundlePass {
    single_outbox: Option<(usize, Bundle)>,
    multi_bundle_outbox: Option<usize>,
    bundles: Vec<Bundle>,
    order: FxHashMap<Bundle, usize>,
    multi_outboxes: FxHashMap<Bundle, Vec<usize>>,
    ready_order: Vec<usize>,
    next: usize,
}

impl BundlePass {
    pub(crate) fn exclude(&mut self, index: usize) {
        if !self.is_active() {
            return;
        }
        if let Some(single) = self.multi_bundle_outbox {
            if single == index {
                self.next = self.bundles.len();
            }
            return;
        }
        self.multi_outboxes.retain(|_, group| {
            group.retain(|&member| member != index);
            !group.is_empty()
        });
    }

    fn is_active(&self) -> bool {
        self.next < self.bundles.len()
    }

    pub(crate) fn start(&mut self, ready: &[usize], outboxes: &[impl OrderedFrames]) {
        if self.is_active() {
            return;
        }
        self.next = 0;
        self.bundles.clear();
        self.single_outbox = None;
        self.multi_bundle_outbox = None;
        if let [index] = ready[..]
            && let Some(bundle) = outboxes[index].single_bundle()
        {
            self.single_outbox = Some((index, bundle));

            return;
        }

        self.order.clear();
        if let [index] = ready[..] {
            self.multi_bundle_outbox = Some(index);
            for run in outboxes[index].runs() {
                if self.bundles.last() == Some(&run.bundle) {
                    continue;
                }
                if self.order.insert(run.bundle, self.bundles.len()).is_some() {
                    break;
                }
                self.bundles.push(run.bundle);
            }
            return;
        }
        self.multi_outboxes.clear();
        self.ready_order.clear();
        self.ready_order.resize(outboxes.len(), usize::MAX);
        for (ready_position, &index) in ready.iter().enumerate() {
            self.ready_order[index] = ready_position;

            let outbox = &outboxes[index];

            for run in outbox.runs() {
                if let Entry::Vacant(entry) = self.order.entry(run.bundle) {
                    entry.insert(self.bundles.len());
                    self.bundles.push(run.bundle);
                }
            }

            if let Some(head_run) = outbox.runs().front() {
                self.multi_outboxes
                    .entry(head_run.bundle)
                    .or_default()
                    .push(index);
            }
        }
    }

    pub(crate) fn next_group(&mut self, frames: &[impl OrderedFrames]) -> Option<Group> {
        if let Some((index, bundle)) = self.single_outbox.take() {
            return Some(Group::Single(bundle, index));
        }

        if let Some(index) = self.multi_bundle_outbox {
            let &bundle = self.bundles.get(self.next)?;
            if frames[index]
                .runs()
                .front()
                .is_none_or(|run| run.bundle != bundle)
            {
                self.next = self.bundles.len();
                return None;
            }
            self.next += 1;
            return Some(Group::Single(bundle, index));
        }

        loop {
            let at = self.next;
            let &bundle = self.bundles.get(at)?;

            self.next += 1;

            let Some(mut outboxes) = self.multi_outboxes.remove(&bundle) else {
                continue;
            };

            outboxes.sort_unstable_by_key(|&index| {
                self.ready_order.get(index).copied().unwrap_or(usize::MAX)
            });

            return Some(Group::Shared(bundle, outboxes));
        }
    }

    pub(crate) fn advance(&mut self, frames: &[impl OrderedFrames], outboxes: Vec<usize>) {
        for index in outboxes {
            let Some(head_run) = frames[index].runs().front() else {
                continue;
            };

            if self
                .order
                .get(&head_run.bundle)
                .is_some_and(|&order| order >= self.next)
            {
                self.multi_outboxes
                    .entry(head_run.bundle)
                    .or_default()
                    .push(index);
            }
        }
    }
}
