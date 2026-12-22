use duplex_scheduler::Scheduler;
use typecast_stream::OutboundRecord;

use crate::channel::DEFAULT_STREAM_WINDOW;
use crate::definition::Role;

pub trait Driver: 'static {
    type Scheduler: Scheduler;
    const CAPABILITIES: Capabilities;
    const STREAM_WINDOW: u32 = DEFAULT_STREAM_WINDOW;
    const RESERVED_HEADER_BYTES: usize = 0;

    fn transport_name(&self) -> &'static str;

    fn send(&self, batch: OutboundRecord);
    /// Bytes of sent batches that the driver hasn't written yet. The transport counts them toward its limit on bytes
    /// awaiting transmission.
    fn queued_bytes(&self) -> usize {
        0
    }

    fn scheduler(&self) -> &Self::Scheduler;
    /// Not suitable for cryptographic keys.
    fn random_bytes(&self) -> [u8; 16];
    /// Drivers without pause support may continue reading.
    fn pause(&self) {}
    fn resume(&self) {}
}

pub type TimerOf<D> = <<D as Driver>::Scheduler as Scheduler>::Timer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const CLIENT: Self = Self(0b001);
    pub const DUPLEX: Self = Self::CLIENT.with(Self::PROVIDER).with(Self::PERSISTENT);
    pub const NONE: Self = Self(0);
    pub const PERSISTENT: Self = Self(0b100);
    pub const PROVIDER: Self = Self(0b010);

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn supports(self, role: Role, requires: Self) -> bool {
        let hosts = match role {
            Role::Client => Self::CLIENT,
            Role::Provider => Self::PROVIDER,
        };

        self.contains(hosts.with(requires))
    }
}
