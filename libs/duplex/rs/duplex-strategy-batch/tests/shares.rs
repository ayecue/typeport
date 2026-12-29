use duplex_strategy::{Bundle, OrderedStrategy};
use duplex_strategy_batch::{BatchStrategy, MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES};

use crate::support::flush::Flush;
use crate::support::outbox::{MetadataOutbox, QueueSet};

#[test]
fn should_round_each_share_down() {
    let share = MAX_BATCH_BYTES / 3;
    let mut flush = Flush::new(
        (0..3)
            .map(|_| MetadataOutbox::with_frames(&[(Bundle::Common, share), (Bundle::Common, 1)]))
            .collect(),
    );

    flush.begin();
    assert!(
        flush
            .strategy
            .plan(&QueueSet(&flush.outboxes), &mut flush.grants)
    );
    assert_eq!(flush.grants.len(), 3);
    assert!(flush.grants.iter().all(|grant| grant.byte_budget == share));
}

#[test]
fn should_clamp_fragment_size_to_min_fragment_bytes_for_small_shares() {
    let mut flush = Flush::new(
        (0..8)
            .map(|_| MetadataOutbox::with_frames(&[(Bundle::Common, MAX_BATCH_BYTES)]))
            .collect(),
    );

    flush.begin();
    assert!(
        flush
            .strategy
            .plan(&QueueSet(&flush.outboxes), &mut flush.grants)
    );
    assert_eq!(flush.grants.len(), 8);
    assert!(
        flush
            .grants
            .iter()
            .all(|grant| grant.byte_budget == MAX_BATCH_BYTES / 8
                && grant.fragment_size == MIN_FRAGMENT_BYTES
                && grant.min_fragment == MIN_FRAGMENT_BYTES)
    );
}

#[test]
fn should_reuse_the_grant_buffer_across_batches() {
    let frames = [(Bundle::Common, 10), (Bundle::Key(1), 10)];
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&frames),
        MetadataOutbox::with_frames(&frames),
    ]);

    flush.begin();
    flush.commit_next().unwrap();

    let buffer = flush.grants.as_ptr();
    let capacity = flush.grants.capacity();

    flush.commit_next().unwrap();

    assert_eq!(flush.grants.len(), 2);
    assert_eq!(flush.grants.as_ptr(), buffer);
    assert_eq!(flush.grants.capacity(), capacity);
}

#[test]
fn should_await_another_batch_after_a_full_one() {
    let strategy = BatchStrategy::new();

    assert_eq!(strategy.target_bytes(), MAX_BATCH_BYTES);
    assert_eq!(strategy.flush_threshold(0), MAX_BATCH_BYTES);
    assert_eq!(
        strategy.flush_threshold(MAX_BATCH_BYTES - 1),
        MAX_BATCH_BYTES
    );
    assert_eq!(
        strategy.flush_threshold(MAX_BATCH_BYTES),
        2 * MAX_BATCH_BYTES
    );
}
