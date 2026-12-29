#[path = "support/limits.rs"]
mod support;

use std::time::Duration;

use duplex_strategy::MAX_BUFFERED_BYTES;
use support::SnapshotFixtures;

use crate::SnapshotLimits;

#[test]
fn should_validate_limits_at_exact_zero_and_maximum_boundaries() {
    assert!(SnapshotFixtures::limits().is_valid());

    assert!(
        SnapshotLimits {
            keys: 1,
            bytes: MAX_BUFFERED_BYTES - 1,
            update_bytes: MAX_BUFFERED_BYTES - 1,
        }
        .is_valid()
    );

    assert!(
        !SnapshotLimits {
            keys: 0,
            ..SnapshotFixtures::limits()
        }
        .is_valid()
    );
    assert!(
        !SnapshotLimits {
            update_bytes: 0,
            ..SnapshotFixtures::limits()
        }
        .is_valid()
    );
    assert!(
        SnapshotLimits {
            bytes: 1_024,
            update_bytes: 1_024,
            ..SnapshotFixtures::limits()
        }
        .is_valid()
    );
    assert!(
        !SnapshotLimits {
            update_bytes: 4_097,
            ..SnapshotFixtures::limits()
        }
        .is_valid()
    );
    assert!(
        !SnapshotLimits {
            bytes: MAX_BUFFERED_BYTES,
            update_bytes: 1,
            ..SnapshotFixtures::limits()
        }
        .is_valid()
    );
}

#[test]
fn should_check_key_and_byte_capacity_inclusively() {
    let limits = SnapshotFixtures::limits();

    assert!(limits.fits(0, 0));
    assert!(limits.fits(limits.keys, limits.bytes));
    assert!(!limits.fits(limits.keys + 1, limits.bytes));
    assert!(!limits.fits(limits.keys, limits.bytes + 1));
}

#[test]
fn should_accept_only_smaller_valid_candidate_limits_and_positive_periods() {
    let base = SnapshotFixtures::limits();

    assert!(base.accepts(SnapshotFixtures::options(SnapshotLimits {
        keys: 1,
        bytes: 1_024,
        update_bytes: 256,
    })));

    assert!(base.accepts(SnapshotFixtures::options(base)));
    assert!(!base.accepts(SnapshotFixtures::options(SnapshotLimits {
        keys: base.keys + 1,
        ..base
    })));
    assert!(!base.accepts(SnapshotFixtures::options(SnapshotLimits {
        update_bytes: base.update_bytes + 1,
        ..base
    })));
    assert!(!base.accepts(SnapshotFixtures::options(SnapshotLimits {
        keys: 0,
        ..base
    })));

    let mut periodic = SnapshotFixtures::options(SnapshotLimits { keys: 8, ..base });

    periodic.interval = Some(Duration::from_millis(1));
    assert!(base.accepts(periodic));
    periodic.interval = Some(Duration::ZERO);
    assert!(!base.accepts(periodic));

    let mut stale = SnapshotFixtures::options(SnapshotLimits { keys: 8, ..base });

    stale.max_age = Duration::ZERO;
    assert!(!base.accepts(stale));

    let invalid_base = SnapshotLimits { keys: 0, ..base };

    assert!(
        !invalid_base.accepts(SnapshotFixtures::options(SnapshotLimits {
            keys: 1,
            ..base
        }))
    );
}
