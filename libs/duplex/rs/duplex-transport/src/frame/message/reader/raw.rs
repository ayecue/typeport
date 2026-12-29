use std::ops::Range;

pub struct RawFrame {
    pub kind: u8,
    pub payload: Range<usize>,
}
