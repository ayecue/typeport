use crate::definition::ErrorCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionMode {
    Tracked,
    Untracked,
}

pub enum Submission {
    Complete,
    Pending,
    Untracked,
    Failure(ErrorCode),
}

#[derive(Clone, Copy, Debug)]
pub struct RecordCapacity {
    pub available: usize,
    pub limit: usize,
}

impl RecordCapacity {
    /// A record over the hard limit can never fit. Let `submit` reject it with `Overload`.
    pub(crate) fn requires_wait(self, bytes: usize) -> bool {
        bytes > self.available && bytes <= self.limit
    }

    #[cfg(feature = "security")]
    pub(crate) fn reserve(self, bytes: usize) -> Self {
        Self {
            available: self.available.saturating_sub(bytes),
            limit: self.limit.saturating_sub(bytes),
        }
    }
}
