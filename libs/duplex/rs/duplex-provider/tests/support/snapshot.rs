use std::time::Duration;

use duplex_provider_strategy_snapshot::{SnapshotLimits, SnapshotOptions};
use duplex_test_support::fixtures::tracking_provider::Status;

pub struct SnapshotFixtures;

impl SnapshotFixtures {
    pub fn limits() -> SnapshotLimits {
        SnapshotLimits {
            keys: 32,
            bytes: 64 * 1024,
            update_bytes: 16 * 1024,
        }
    }

    pub fn options() -> SnapshotOptions {
        SnapshotOptions {
            limits: Self::limits(),
            interval: None,
            max_age: Duration::from_secs(60),
        }
    }

    pub fn status(text: &str, entity_id: u32) -> Status<'static> {
        Status {
            text: text.to_owned().into(),
            entity_id,
        }
    }
}
