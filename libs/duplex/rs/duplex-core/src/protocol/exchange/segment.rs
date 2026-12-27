use crate::definition::FrameKind;

#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageSegment {
    Message,
    MessageItem,
    MessageEnd,
    ResponseStart,
    ResponseItem,
    ResponseEnd,
    Failure,
}

impl MessageSegment {
    #[must_use]
    pub fn is_response(self) -> bool {
        matches!(
            self,
            Self::ResponseStart | Self::ResponseItem | Self::ResponseEnd | Self::Failure
        )
    }

    pub fn frame_kind(self) -> FrameKind {
        match self {
            Self::Message => FrameKind::Message,
            Self::MessageItem => FrameKind::MessageItem,
            Self::MessageEnd => FrameKind::MessageEnd,
            Self::ResponseStart => FrameKind::ResponseStart,
            Self::ResponseItem => FrameKind::ResponseItem,
            Self::ResponseEnd => FrameKind::ResponseEnd,
            Self::Failure => FrameKind::Failure,
        }
    }

    pub fn is_response_end(self) -> bool {
        matches!(self, Self::ResponseEnd | Self::Failure)
    }
}

#[cfg(test)]
#[path = "tests/segment.rs"]
mod tests;
