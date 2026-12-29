use crate::{FrameKind, MessageSegment};

#[test]
fn should_classify_response_segments_and_terminal_segments() {
    use MessageSegment::{
        Failure, Message, MessageEnd, MessageItem, ResponseEnd, ResponseItem, ResponseStart,
    };

    let cases = [
        (Message, FrameKind::Message, false, false),
        (MessageItem, FrameKind::MessageItem, false, false),
        (MessageEnd, FrameKind::MessageEnd, false, false),
        (ResponseStart, FrameKind::ResponseStart, true, false),
        (ResponseItem, FrameKind::ResponseItem, true, false),
        (ResponseEnd, FrameKind::ResponseEnd, true, true),
        (Failure, FrameKind::Failure, true, true),
    ];

    for (segment, frame_kind, is_response, is_end) in cases {
        assert_eq!(segment.frame_kind(), frame_kind);
        assert_eq!(segment.is_response(), is_response);
        assert_eq!(segment.is_response_end(), is_end);
    }
}

#[test]
fn should_map_frame_kinds_to_wire_bytes_below_the_last_frame_bit() {
    let kinds: Vec<FrameKind> = (0..=u32::from(u8::MAX))
        .filter_map(|value| FrameKind::try_from(value).ok())
        .collect();

    assert_eq!(kinds.len(), 20);
    for kind in kinds {
        assert!(kind.byte() < 0x80);
        assert_eq!(FrameKind::try_from(u32::from(kind)), Ok(kind));
        assert_eq!(u32::from(kind), u32::from(kind.byte()));
    }

    assert!(FrameKind::try_from(20).is_err());
    assert!(FrameKind::try_from(u32::MAX).is_err());
}
