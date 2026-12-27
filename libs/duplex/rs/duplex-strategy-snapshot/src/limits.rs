use std::time::Duration;

use duplex_strategy::MAX_BUFFERED_BYTES;

#[derive(Debug, Clone, Copy)]
pub struct SnapshotLimits {
    pub keys: usize,
    pub bytes: usize,
    pub update_bytes: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct SnapshotOptions {
    pub limits: SnapshotLimits,
    pub interval: Option<Duration>,
    pub max_age: Duration,
}

impl SnapshotLimits {
    pub(crate) fn is_valid(self) -> bool {
        self.keys > 0
            && self.update_bytes > 0
            && self.update_bytes <= self.bytes
            && self.bytes < MAX_BUFFERED_BYTES
    }

    pub(crate) fn fits(self, keys: usize, bytes: usize) -> bool {
        keys <= self.keys && bytes <= self.bytes
    }

    pub(crate) fn accepts(self, options: SnapshotOptions) -> bool {
        let limits = options.limits;

        self.is_valid()
            && limits.is_valid()
            && self.fits(limits.keys, limits.bytes)
            && limits.update_bytes <= self.update_bytes
            && !options.max_age.is_zero()
            && options.interval.is_none_or(|period| !period.is_zero())
    }
}

#[cfg(test)]
#[path = "tests/limits.rs"]
mod tests;
