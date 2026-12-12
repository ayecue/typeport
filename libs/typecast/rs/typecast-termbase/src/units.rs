pub struct Unit;

impl Unit {
    pub const BITS: u32 = 15;
    /// Set on every varuint unit but the last.
    pub const CONTINUATION: u16 = 0x4000;
    pub const COUNT: u32 = 0x8000;
    pub const FIRST: u32 = 0x4000;
    pub const PAYLOAD: u16 = 0x3fff;
    pub const PAYLOAD_BITS: u32 = 14;

    #[must_use]
    pub fn to_char(value: u16) -> char {
        debug_assert!(u32::from(value) < Self::COUNT, "a unit carries 15 bits");

        char::from_u32(Self::FIRST + u32::from(value)).expect("U+4000 to U+BFFF are characters")
    }

    #[must_use]
    pub fn from_char(character: char) -> Option<u16> {
        u32::from(character)
            .checked_sub(Self::FIRST)
            .filter(|value| *value < Self::COUNT)
            .and_then(|value| u16::try_from(value).ok())
    }

    pub fn push_varuint(text: &mut String, mut value: u64) {
        while value > u64::from(Self::PAYLOAD) {
            text.push(Self::to_char(Self::to_payload(value) | Self::CONTINUATION));
            value >>= Self::PAYLOAD_BITS;
        }

        text.push(Self::to_char(Self::to_payload(value)));
    }

    fn to_payload(value: u64) -> u16 {
        u16::try_from(value & u64::from(Self::PAYLOAD)).expect("a payload carries 14 bits")
    }
}
