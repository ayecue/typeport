use duplex_strategy::{Bundle, OrderedPlanner};
use duplex_strategy_batch::{BatchPlanner, MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES};

use crate::support::flush::Flush;
use crate::support::outbox::MetadataOutbox;

#[test]
fn should_round_each_share_down() {
    let share = MAX_BATCH_BYTES / 3;
    let mut flush = Flush::new(
        (0..3)
            .map(|_| MetadataOutbox::with_frames(&[(Bundle::Common, share), (Bundle::Common, 1)]))
            .collect(),
    );

    flush.begin();

    assert_eq!(
        flush.commit_next(),
        Some(vec![(0, 0, share), (1, 0, share), (2, 0, share)])
    );
}

#[test]
fn should_send_a_first_frame_that_exceeds_its_share() {
    let size = MIN_FRAGMENT_BYTES - 1;
    let mut flush = Flush::new(
        (0..8)
            .map(|_| MetadataOutbox::with_frames(&[(Bundle::Common, size), (Bundle::Common, 1)]))
            .collect(),
    );

    flush.begin();

    let expected: Vec<_> = (0..8).map(|index| (index, 0, size)).collect();

    assert!(size > MAX_BATCH_BYTES / 8);
    assert_eq!(flush.commit_next(), Some(expected));
}

#[test]
fn should_reuse_the_slices_of_earlier_batches() {
    let frames = [(Bundle::Common, 10), (Bundle::Key(1), 10)];
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&frames),
        MetadataOutbox::with_frames(&frames),
    ]);

    flush.begin();
    flush.commit_next().unwrap();

    let buffer = flush.slices.as_ptr();
    let capacity = flush.slices.capacity();

    flush.commit_next().unwrap();

    assert_eq!(flush.slices.len(), 2);
    assert_eq!(flush.slices.as_ptr(), buffer);
    assert_eq!(flush.slices.capacity(), capacity);
}

#[test]
fn should_wait_for_another_batch_after_a_full_one() {
    assert_eq!(BatchPlanner::TARGET_BYTES, MAX_BATCH_BYTES);
    assert_eq!(BatchPlanner::flush_threshold(0), MAX_BATCH_BYTES);
    assert_eq!(
        BatchPlanner::flush_threshold(MAX_BATCH_BYTES - 1),
        MAX_BATCH_BYTES
    );
    assert_eq!(
        BatchPlanner::flush_threshold(MAX_BATCH_BYTES),
        2 * MAX_BATCH_BYTES
    );
}
