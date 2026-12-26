use duplex_strategy::{Bundle, SliceContent};
use duplex_strategy_batch::{MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES};

use crate::support::flush::Flush;
use crate::support::outbox::MetadataOutbox;

#[test]
fn should_split_a_large_frame_into_fragments() {
    let size = MetadataOutbox::HEADER_BYTES + MAX_BATCH_BYTES + 1;
    let mut flush = Flush::new(vec![MetadataOutbox::with_frames(&[(Bundle::Common, size)])]);

    flush.begin();
    assert_eq!(
        flush.commit_next(),
        Some(vec![(0, 0, MetadataOutbox::HEADER_BYTES + MAX_BATCH_BYTES)])
    );
    assert!(matches!(
        flush.slices[0].content,
        SliceContent::Fragment {
            ends: false,
            ends_frame: false,
            skip: MetadataOutbox::HEADER_BYTES
        }
    ));

    flush.begin();
    assert_eq!(
        flush.commit_next(),
        Some(vec![(
            0,
            MetadataOutbox::HEADER_BYTES + MAX_BATCH_BYTES,
            size
        )])
    );
    assert!(matches!(
        flush.slices[0].content,
        SliceContent::Fragment {
            ends: true,
            ends_frame: true,
            skip: 0
        }
    ));

    flush.begin();
    assert_eq!(flush.commit_next(), None);
}

#[test]
fn should_end_a_fragment_that_fills_its_batch_exactly() {
    let size = MetadataOutbox::HEADER_BYTES + MAX_BATCH_BYTES;
    let mut flush = Flush::new(vec![MetadataOutbox::with_frames(&[(Bundle::Common, size)])]);

    flush.begin();

    assert_eq!(flush.commit_next(), Some(vec![(0, 0, size)]));
    assert!(matches!(
        flush.slices[0].content,
        SliceContent::Fragment {
            ends: true,
            ends_frame: true,
            skip: MetadataOutbox::HEADER_BYTES
        }
    ));
}

#[test]
fn should_fill_a_batch_with_a_fragment_of_at_least_the_minimum() {
    for (left, expected_slices) in [(MIN_FRAGMENT_BYTES, 2), (MIN_FRAGMENT_BYTES - 1, 1)] {
        let first = MAX_BATCH_BYTES - left;
        let mut flush = Flush::new(vec![MetadataOutbox::with_frames(&[
            (Bundle::Common, first),
            (Bundle::Common, 2 * MAX_BATCH_BYTES),
        ])]);

        flush.begin();

        let slices = flush.commit_next().unwrap();

        assert_eq!(slices.len(), expected_slices, "{left} bytes left");
        assert_eq!(slices[0], (0, 0, first));
        if let Some(&fragment) = slices.get(1) {
            assert_eq!(
                fragment,
                (0, first, first + MetadataOutbox::HEADER_BYTES + left)
            );
        }
    }
}

#[test]
fn should_send_fragments_of_the_minimum_from_small_shares() {
    let mut flush = Flush::new(
        (0..8)
            .map(|_| MetadataOutbox::with_frames(&[(Bundle::Common, MAX_BATCH_BYTES)]))
            .collect(),
    );

    flush.begin();

    let expected: Vec<_> = (0..8)
        .map(|index| (index, 0, MetadataOutbox::HEADER_BYTES + MIN_FRAGMENT_BYTES))
        .collect();

    assert_eq!(flush.commit_next(), Some(expected));
}
