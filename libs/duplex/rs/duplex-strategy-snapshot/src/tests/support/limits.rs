use std::time::Duration;

use crate::{SnapshotLimits, SnapshotOptions};

pub struct SnapshotFixtures;

impl SnapshotFixtures {
    pub fn limits() -> SnapshotLimits {
        SnapshotLimits {
            keys: 64,
            bytes: 4_096,
            update_bytes: 1_024,
        }
    }

    pub fn options(limits: SnapshotLimits) -> SnapshotOptions {
        SnapshotOptions {
            limits,
            interval: None,
            max_age: Duration::from_secs(1),
        }
    }
}
