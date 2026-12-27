use std::fmt::{self, Display, Formatter};
use std::num::NonZeroU32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConnectionId(NonZeroU32);

const _: () = assert!(size_of::<Option<ConnectionId>>() == size_of::<u32>());

impl ConnectionId {
    pub const FIRST: Self = Self(NonZeroU32::MIN);

    #[must_use]
    pub const fn new(id: u32) -> Option<Self> {
        match NonZeroU32::new(id) {
            Some(id) => Some(Self(id)),
            None => None,
        }
    }

    #[must_use]
    pub const fn value(self) -> u32 {
        self.0.get()
    }

    #[must_use]
    pub fn to_u32(id: Option<Self>) -> u32 {
        id.map_or(0, Self::value)
    }
}

impl Display for ConnectionId {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
#[path = "tests/connection_id.rs"]
mod tests;
