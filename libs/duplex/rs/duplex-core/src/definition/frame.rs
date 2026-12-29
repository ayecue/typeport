use super::FrameKind;

impl FrameKind {
    pub const fn byte(self) -> u8 {
        self as u8
    }
}
