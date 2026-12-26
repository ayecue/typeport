use duplex_strategy::Bundle;

use crate::support::flush::Flush;
use crate::support::outbox::{FIRST, MetadataOutbox, SECOND};

#[test]
fn should_send_bundles_in_the_order_they_first_appear() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(SECOND, 10), (FIRST, 20)]),
        MetadataOutbox::with_frames(&[(FIRST, 30), (Bundle::Common, 40)]),
    ]);

    flush.begin();

    assert_eq!(flush.commit_next(), Some(vec![(0, 0, 10)]));
    assert_eq!(flush.commit_next(), Some(vec![(0, 10, 30), (1, 0, 30)]));
    assert_eq!(flush.commit_next(), Some(vec![(1, 30, 70)]));
    assert_eq!(flush.commit_next(), None);
}

#[test]
fn should_order_the_outboxes_of_a_bundle_by_readiness() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(FIRST, 10)]),
        MetadataOutbox::with_frames(&[(FIRST, 10)]),
        MetadataOutbox::with_frames(&[(SECOND, 10), (FIRST, 20)]),
    ]);

    flush.begin_with(&[2, 1, 0]);

    assert_eq!(flush.commit_next(), Some(vec![(2, 0, 10)]));
    assert_eq!(
        flush.commit_next(),
        Some(vec![(2, 10, 30), (1, 0, 10), (0, 0, 10)])
    );
}

#[test]
fn should_send_a_bundle_once_per_pass() {
    let mut flush = Flush::new(vec![MetadataOutbox::with_frames(&[
        (FIRST, 10),
        (SECOND, 10),
        (FIRST, 10),
    ])]);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(0, 0, 10)]));
    assert_eq!(flush.commit_next(), Some(vec![(0, 10, 20)]));
    assert_eq!(flush.commit_next(), None);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(0, 20, 30)]));
}

#[test]
fn should_resume_an_interrupted_pass_before_later_bundles() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
    ]);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(0, 0, 10), (1, 0, 10)]));

    flush
        .outboxes
        .push(MetadataOutbox::with_frames(&[(FIRST, 10)]));
    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(0, 10, 20), (1, 10, 20)]));
    assert_eq!(flush.commit_next(), None);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(2, 0, 10)]));
}

#[test]
fn should_exclude_a_separately_sent_route_from_the_pass() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(FIRST, 10)]),
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
    ]);

    flush.begin();

    assert_eq!(flush.commit_route(1), vec![(1, 0, 10)]);
    assert_eq!(flush.commit_next(), Some(vec![(0, 0, 10)]));
    assert_eq!(flush.commit_next(), None);
}
