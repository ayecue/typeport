use std::time::Duration;

use duplex_strategy::FrameId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingUpdate {
    pub handle: FrameId,
    pub bytes: usize,
    pub eligible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub key: u32,
    pub bytes: usize,
    pub now: Duration,
    pub interval: Option<Duration>,
    pub max_age: Duration,
    pub deadline: Option<Duration>,
    pub previous: Option<PendingUpdate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proposal {
    Insert {
        deadline: Option<Duration>,
        expires: Duration,
    },
    Replace {
        handle: FrameId,
        expires: Duration,
    },
    Refuse,
}

pub type DeliveryPolicy = fn(Update) -> Proposal;

impl Update {
    /// Replacing a value preserves the key's position and flush deadline.
    #[must_use]
    pub fn propose(self) -> Proposal {
        let expires = self.now.saturating_add(self.max_age);

        if let Some(previous) = self.previous {
            return Proposal::Replace {
                handle: previous.handle,
                expires,
            };
        }

        let deadline = self
            .deadline
            .or_else(|| self.interval.map(|period| self.now.saturating_add(period)));

        Proposal::Insert { deadline, expires }
    }
}
