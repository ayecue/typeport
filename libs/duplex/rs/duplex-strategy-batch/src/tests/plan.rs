#[path = "support/plan.rs"]
mod support;

use duplex_strategy::{Bundle, PlannedSlice, SliceContent};
use support::FrameStore;

use crate::fragment::Fragment;
use crate::plan::{MAX_BATCH_BYTES, RangePlanner};

#[test]
fn should_plan_entire_frames_within_bundle_and_clear_previous_slices() {
    let store = FrameStore::with_runs(&[
        (Bundle::Common, &[1_000, 2_000, 3_000]),
        (Bundle::Key(1), &[4_000]),
    ]);
    let stores = [store];
    let mut slices = Vec::<PlannedSlice<()>>::new();

    slices.push(PlannedSlice::create_frames(99, None, 0, 1, 0));

    RangePlanner::plan_batch(&stores, Bundle::Common, &[0], &mut slices);

    assert_eq!(slices.len(), 1);

    let slice = &slices[0];

    assert_eq!(slice.outbox, 0);
    assert_eq!(slice.start, 0);
    assert_eq!(slice.end, 6_000);
    assert!(matches!(
        slice.content,
        SliceContent::Frames { last: 3_000 }
    ));

    let empty_store = [FrameStore::with_runs(&[(Bundle::Key(2), &[10])])];

    RangePlanner::plan_batch(&empty_store, Bundle::Common, &[0], &mut slices);
    assert!(slices.is_empty());
}

#[test]
fn should_respect_per_outbox_share_budget_and_fragment_oversized_first_frame() {
    let oversized = [FrameStore::with_runs(&[(Bundle::Common, &[100_000])])];
    let mut slices = Vec::new();

    RangePlanner::plan_batch(&oversized, Bundle::Common, &[0], &mut slices);
    assert_eq!(slices.len(), 1);

    let slice = &slices[0];

    assert_eq!(slice.start, 0);
    assert_eq!(slice.end, MAX_BATCH_BYTES);
    assert!(matches!(
        slice.content,
        SliceContent::Fragment {
            ends: false,
            ends_frame: false,
            ..
        }
    ));

    let first = FrameStore::with_runs(&[(Bundle::Common, &[20_000, 20_000, 20_000])]);
    let second = FrameStore::with_runs(&[(Bundle::Common, &[1_000])]);
    let pair = [first, second];

    RangePlanner::plan_batch(&pair, Bundle::Common, &[0, 1], &mut slices);

    assert_eq!(slices.len(), 2);
    assert_eq!(slices[0].outbox, 0);
    assert_eq!(slices[0].start, 0);
    assert_eq!(slices[0].end, 20_000);
    assert_eq!(slices[1].outbox, 1);
    assert_eq!(slices[1].end, 1_000);
}

#[test]
fn should_continue_next_fragment_from_requested_offset_clamped_to_frame_end() {
    let store = FrameStore::with_runs(&[(Bundle::Common, &[100_000])])
        .with_unsent_start(0)
        .with_next_fragment_start(40_000);
    let mut slices = Vec::new();

    RangePlanner::plan_batch(&[store], Bundle::Common, &[0], &mut slices);
    assert_eq!(slices.len(), 1);

    let slice = &slices[0];

    assert_eq!(slice.start, 40_000);
    assert_eq!(slice.end, 100_000);
    assert!(matches!(
        slice.content,
        SliceContent::Fragment {
            ends: true,
            ends_frame: true,
            skip: 0,
        }
    ));
}

#[test]
fn should_reject_fragment_creation_when_frame_has_no_fragment_content() {
    let store = FrameStore::without_fragments(&[20_000]);

    assert!(Fragment::create_first(&store, 0, 20_000, 10_000).is_none());
    assert!(Fragment::create_next(&store, 0, 20_000, 5_000, 10_000).is_none());

    let with_header = FrameStore::with_runs(&[(Bundle::Common, &[20_000])]).with_header(4);
    let fragment = Fragment::create_first(&with_header, 0, 20_000, 8_000)
        .expect("fragment content exists when enabled");
    let slice = fragment.into_slice(3, Some(7_u32));

    assert_eq!(slice.outbox, 3);
    assert_eq!(slice.connection, Some(7));
    assert_eq!(slice.start, 0);
    assert_eq!(slice.end, 8_004);
    assert!(matches!(
        slice.content,
        SliceContent::Fragment {
            ends: false,
            ends_frame: false,
            skip: 4,
        }
    ));
}
