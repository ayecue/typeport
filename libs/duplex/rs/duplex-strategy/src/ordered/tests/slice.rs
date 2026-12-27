use crate::{PlannedSlice, SliceContent};

#[test]
fn should_construct_frame_slices_with_exact_bounds() {
    let slice = PlannedSlice::<u32>::create_frames(2, Some(9), 3, 8, 7);

    assert_eq!(slice.outbox, 2);
    assert_eq!(slice.connection, Some(9));
    assert_eq!(slice.start, 3);
    assert_eq!(slice.end, 8);
    assert!(matches!(slice.content, SliceContent::Frames { last: 7 }));
}

#[test]
fn should_distinguish_frame_end_from_stream_end_in_fragments() {
    let middle = PlannedSlice::<u32>::create_fragment(1, None, 10, 14, 15, 20, true);

    assert_eq!(middle.start, 10);
    assert_eq!(middle.end, 15);
    assert!(matches!(
        middle.content,
        SliceContent::Fragment {
            ends: false,
            ends_frame: false,
            skip: 4
        }
    ));

    let frame_not_stream_end = PlannedSlice::<u32>::create_fragment(1, None, 10, 10, 20, 20, false);

    assert!(matches!(
        frame_not_stream_end.content,
        SliceContent::Fragment {
            ends: false,
            ends_frame: true,
            skip: 0
        }
    ));

    let stream_end = PlannedSlice::<u32>::create_fragment(1, None, 10, 19, 20, 20, true);

    assert!(matches!(
        stream_end.content,
        SliceContent::Fragment {
            ends: true,
            ends_frame: true,
            skip: 9
        }
    ));
}
