use crate::definition::FrameKind;
use crate::frame::LAST_FRAME;

#[test]
fn should_keep_every_frame_kind_below_the_last_frame_bit() {
    let kinds: Vec<FrameKind> = (0..=u32::from(u8::MAX))
        .filter_map(|value| FrameKind::try_from(value).ok())
        .collect();

    assert!(kinds.contains(&FrameKind::Fragment));
    assert!(kinds.iter().all(|kind| kind.byte() & LAST_FRAME == 0));
}
