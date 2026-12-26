use crate::definition::CORE;

pub const CORE_MAJOR: u8 = CORE.major.to_le_bytes()[0];
const _: () = assert!(
    CORE.major <= u8::MAX as u16,
    "a core's major fits in a byte"
);

pub(crate) const LAST_FRAME: u8 = 0x80;

#[cfg(test)]
#[path = "tests/format.rs"]
mod tests;
