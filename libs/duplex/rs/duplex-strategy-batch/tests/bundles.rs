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

    assert_eq!(flush.commit_next(), Some(vec![(0, SECOND, 10)]));
    assert_eq!(
        flush.commit_next(),
        Some(vec![(0, FIRST, 20), (1, FIRST, 30)])
    );
    assert_eq!(flush.commit_next(), Some(vec![(1, Bundle::Common, 40)]));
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

    assert_eq!(flush.commit_next(), Some(vec![(2, SECOND, 10)]));
    assert_eq!(
        flush.commit_next(),
        Some(vec![(2, FIRST, 20), (1, FIRST, 10), (0, FIRST, 10)])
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
    assert_eq!(flush.commit_next(), Some(vec![(0, FIRST, 10)]));
    assert_eq!(flush.commit_next(), Some(vec![(0, SECOND, 10)]));
    assert_eq!(flush.commit_next(), None);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(0, FIRST, 10)]));
}

#[test]
fn should_resume_an_interrupted_pass_before_later_bundles() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
    ]);

    flush.begin();
    assert_eq!(
        flush.commit_next(),
        Some(vec![(0, FIRST, 10), (1, FIRST, 10)])
    );

    flush
        .outboxes
        .push(MetadataOutbox::with_frames(&[(FIRST, 10)]));
    flush.begin();
    assert_eq!(
        flush.commit_next(),
        Some(vec![(0, SECOND, 10), (1, SECOND, 10)])
    );
    assert_eq!(flush.commit_next(), None);

    flush.begin();
    assert_eq!(flush.commit_next(), Some(vec![(2, FIRST, 10)]));
}

#[test]
fn should_exclude_a_separately_sent_route_from_the_pass() {
    let mut flush = Flush::new(vec![
        MetadataOutbox::with_frames(&[(FIRST, 10)]),
        MetadataOutbox::with_frames(&[(FIRST, 10), (SECOND, 10)]),
    ]);

    flush.begin();

    assert_eq!(flush.commit_route(1), Some((1, FIRST, 10)));
    assert_eq!(flush.commit_next(), Some(vec![(0, FIRST, 10)]));
    assert_eq!(flush.commit_next(), None);
}
