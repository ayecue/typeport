use std::time::Duration;

use duplex_strategy::{BindingId, DeliveryError, MAX_BUFFERED_BYTES, Strategy};
use duplex_strategy_snapshot::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};

use crate::support::fixture::SnapshotFixture;

#[test]
fn should_validate_the_limits_of_the_transport() {
    let largest = SnapshotLimits {
        bytes: MAX_BUFFERED_BYTES - 1,
        update_bytes: MAX_BUFFERED_BYTES - 1,
        ..SnapshotFixture::LIMITS
    };
    let invalid = [
        SnapshotLimits {
            keys: 0,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            update_bytes: 0,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            update_bytes: SnapshotFixture::LIMITS.bytes + 1,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            bytes: MAX_BUFFERED_BYTES,
            ..SnapshotFixture::LIMITS
        },
    ];

    assert_eq!(SnapshotStrategy::new(largest).validate(), Ok(()));
    for limits in invalid {
        let mut snapshots = SnapshotStrategy::new(limits);

        assert_eq!(snapshots.validate(), Err(DeliveryError::Unavailable));
        assert_eq!(
            snapshots.bind(BindingId::allocate().unwrap(), SnapshotFixture::MANUAL),
            Err(DeliveryError::Unavailable)
        );
    }
}

#[test]
fn should_reject_options_beyond_the_limits_of_the_transport() {
    let mut snapshots = SnapshotStrategy::new(SnapshotFixture::LIMITS);
    let options = [
        SnapshotLimits {
            keys: 4,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            bytes: 101,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            update_bytes: 51,
            ..SnapshotFixture::LIMITS
        },
        SnapshotLimits {
            keys: 0,
            ..SnapshotFixture::LIMITS
        },
    ]
    .map(|limits| SnapshotOptions {
        limits,
        ..SnapshotFixture::MANUAL
    })
    .into_iter()
    .chain([
        SnapshotOptions {
            max_age: Duration::ZERO,
            ..SnapshotFixture::MANUAL
        },
        SnapshotOptions {
            interval: Some(Duration::ZERO),
            ..SnapshotFixture::MANUAL
        },
    ]);

    for options in options {
        assert_eq!(
            snapshots.bind(BindingId::allocate().unwrap(), options),
            Err(DeliveryError::Unavailable),
            "{options:?}"
        );
    }
}

#[test]
fn should_bind_an_id_once() {
    let mut snapshots = SnapshotStrategy::new(SnapshotFixture::LIMITS);
    let binding = BindingId::allocate().unwrap();

    assert_eq!(
        snapshots.bind(binding, SnapshotFixture::MANUAL),
        Ok(SnapshotFixture::LIMITS.update_bytes)
    );
    assert_eq!(
        snapshots.bind(binding, SnapshotFixture::MANUAL),
        Err(DeliveryError::Unavailable)
    );
}
