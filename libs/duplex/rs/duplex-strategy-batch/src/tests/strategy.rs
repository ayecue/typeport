use duplex_strategy::{Bundle, OrderedQueues, OrderedStrategy, OutboxGrant};

use crate::{BatchStrategy, MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES};

struct FakeQueues {
    bundles: Vec<Vec<Bundle>>,
}

impl FakeQueues {
    fn new(bundles: Vec<Vec<Bundle>>) -> Self {
        Self { bundles }
    }
}

impl OrderedQueues for FakeQueues {
    fn len(&self) -> usize {
        self.bundles.len()
    }

    fn front_bundle(&self, outbox: usize) -> Option<Bundle> {
        self.bundles.get(outbox)?.first().copied()
    }

    fn single_bundle(&self, outbox: usize) -> Option<Bundle> {
        let bundles = self.bundles.get(outbox)?;
        let first = *bundles.first()?;

        bundles.iter().all(|&b| b == first).then_some(first)
    }

    fn visit_bundles(&self, outbox: usize, visit: &mut dyn FnMut(Bundle) -> bool) {
        let Some(bundles) = self.bundles.get(outbox) else {
            return;
        };

        for &bundle in bundles {
            if !visit(bundle) {
                break;
            }
        }
    }

    fn pending_bytes(&self, outbox: usize) -> usize {
        self.bundles.get(outbox).map_or(0, Vec::len)
    }

    fn is_fragmenting(&self, _outbox: usize) -> bool {
        false
    }
}

#[test]
fn should_share_batch_budget_fairly_across_routes_in_bundle_order() {
    let mut strategy = BatchStrategy::new();
    let mut queues = FakeQueues::new(vec![
        vec![Bundle::Common, Bundle::Key(1)],
        vec![Bundle::Common],
        vec![Bundle::Key(1)],
    ]);
    let mut grants = Vec::new();

    strategy.begin(&[0, 1, 2], &queues);
    assert!(strategy.plan(&queues, &mut grants));
    assert_eq!(grants.len(), 2);
    assert_eq!(
        grants[0],
        OutboxGrant::budget(
            0,
            Bundle::Common,
            MAX_BATCH_BYTES / 2,
            MAX_BATCH_BYTES / 2,
            MIN_FRAGMENT_BYTES
        )
    );
    assert_eq!(
        grants[1],
        OutboxGrant::budget(
            1,
            Bundle::Common,
            MAX_BATCH_BYTES / 2,
            MAX_BATCH_BYTES / 2,
            MIN_FRAGMENT_BYTES
        )
    );

    queues.bundles[0].remove(0);
    queues.bundles[1].clear();
    strategy.commit(&queues);

    assert!(strategy.plan(&queues, &mut grants));
    assert_eq!(grants.len(), 2);
    assert_eq!(grants[0].outbox, 0);
    assert_eq!(grants[0].bundle, Bundle::Key(1));
    assert_eq!(grants[1].outbox, 2);
    assert_eq!(grants[1].bundle, Bundle::Key(1));
}

#[test]
fn should_clamp_fragment_size_to_min_fragment_bytes_when_many_routes_share_a_bundle() {
    let mut strategy = BatchStrategy::new();
    let queues = FakeQueues::new(vec![vec![Bundle::Common]; 8]);
    let mut grants = Vec::new();

    strategy.begin(&[0, 1, 2, 3, 4, 5, 6, 7], &queues);
    assert!(strategy.plan(&queues, &mut grants));
    assert_eq!(grants.len(), 8);
    assert_eq!(grants[0].byte_budget, MAX_BATCH_BYTES / 8);
    assert_eq!(grants[0].fragment_size, MIN_FRAGMENT_BYTES);
    assert_eq!(grants[0].min_fragment, MIN_FRAGMENT_BYTES);
}

#[test]
fn should_support_custom_target_and_flush_thresholds() {
    let strategy = BatchStrategy::with_limits(8 * 1024, 2 * 1024);

    assert_eq!(strategy.target_bytes(), 8 * 1024);
    assert_eq!(strategy.flush_threshold(0), 8 * 1024);
    assert_eq!(strategy.flush_threshold(8 * 1024), 16 * 1024);
}
