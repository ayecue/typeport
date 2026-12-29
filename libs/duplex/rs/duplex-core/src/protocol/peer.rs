use std::time::Duration;

use crate::{MessageRequirementTable, Protocol, Side};

#[doc(hidden)]
pub trait Peer: 'static {
    type Protocol: Protocol;
    type Side: Side;
    type Remote: Peer<Protocol = Self::Protocol, Remote = Self, Side = <Self::Side as Side>::Opposite>;
    #[doc(hidden)]
    const SEND_REQUIREMENTS: &'static [&'static MessageRequirementTable] = &[];
    #[doc(hidden)]
    const TIMEOUTS: &'static [Option<Duration>] = &[];
}
