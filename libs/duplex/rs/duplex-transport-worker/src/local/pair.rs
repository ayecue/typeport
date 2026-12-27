use duplex_transport::{DriverCapabilities, PreparedTransport, Scheduler};

use super::driver::MemoryDriver;
use super::link::LinkEnd;
use crate::{TransportSetup, WorkerFamily};

type PreparedPair<S, A, B> = (
    PreparedTransport<MemoryDriver<S, A>>,
    PreparedTransport<MemoryDriver<S, B>>,
);

/// Two connected ends on one thread, each limited to the roles of its attachment.
pub struct MemoryPair<S: Scheduler, A, B> {
    pub first: MemoryDriver<S, A>,
    pub second: MemoryDriver<S, B>,
}

impl<S, A, B> MemoryPair<S, A, B>
where
    S: Scheduler,
    A: DriverCapabilities<TransportKind = WorkerFamily>,
    B: DriverCapabilities<TransportKind = WorkerFamily>,
{
    #[must_use]
    pub fn new(scheduler: S, first: A, second: B) -> Self {
        let seed = u64::try_from(scheduler.now().as_nanos()).unwrap_or(u64::MAX);
        let (first_end, second_end) = LinkEnd::create_pair(scheduler);

        Self {
            first: MemoryDriver::new(first_end, seed, first),
            second: MemoryDriver::new(second_end, !seed, second),
        }
    }

    /// Start both owners in either order. Dropping one, or a failed start, ends the other.
    pub fn prepare(
        self,
        first: impl Into<TransportSetup>,
        second: impl Into<TransportSetup>,
    ) -> PreparedPair<S, A, B> {
        (
            first.into().prepare(self.first),
            second.into().prepare(self.second),
        )
    }
}
