#[path = "support/lib.rs"]
mod support;

use std::time::Duration;

use duplex_strategy::{
    BindingId, Delivery, DeliveryError, DeliverySubmission, MAX_BUFFERED_BYTES, Selection, Strategy,
};
use support::StoreRecorder;

use crate::{SnapshotLimits, SnapshotOptions, SnapshotStrategy};

#[test]
fn should_validate_strategy_limits_at_exact_boundaries() {
    let valid = SnapshotLimits {
        keys: 3,
        bytes: 100,
        update_bytes: 50,
    };

    assert_eq!(SnapshotStrategy::new(valid).validate(), Ok(()));
    assert_eq!(
        SnapshotStrategy::new(SnapshotLimits {
            keys: 3,
            bytes: MAX_BUFFERED_BYTES - 1,
            update_bytes: MAX_BUFFERED_BYTES - 1,
        })
        .validate(),
        Ok(())
    );

    for invalid in [
        SnapshotLimits { keys: 0, ..valid },
        SnapshotLimits {
            update_bytes: 0,
            ..valid
        },
        SnapshotLimits {
            update_bytes: 101,
            ..valid
        },
        SnapshotLimits {
            bytes: MAX_BUFFERED_BYTES,
            update_bytes: MAX_BUFFERED_BYTES,
            ..valid
        },
    ] {
        assert_eq!(
            SnapshotStrategy::new(invalid).validate(),
            Err(DeliveryError::Unavailable)
        );
    }
}

#[test]
fn should_bind_options_once_per_binding_and_within_strategy_limits() {
    let limits = SnapshotLimits {
        keys: 4,
        bytes: 200,
        update_bytes: 50,
    };
    let options = SnapshotOptions {
        limits: SnapshotLimits {
            keys: 2,
            bytes: 100,
            update_bytes: 40,
        },
        interval: None,
        max_age: Duration::from_millis(100),
    };
    let mut snapshots = SnapshotStrategy::new(limits);
    let first = BindingId::allocate().unwrap();
    let second = BindingId::allocate().unwrap();

    assert_eq!(snapshots.bind(first, options), Ok(40));
    assert_eq!(
        snapshots.bind(first, options),
        Err(DeliveryError::Unavailable)
    );

    for rejected in [
        SnapshotOptions {
            max_age: Duration::ZERO,
            ..options
        },
        SnapshotOptions {
            interval: Some(Duration::ZERO),
            ..options
        },
        SnapshotOptions {
            limits: SnapshotLimits {
                keys: 5,
                ..options.limits
            },
            ..options
        },
        SnapshotOptions {
            limits: SnapshotLimits {
                bytes: 201,
                ..options.limits
            },
            ..options
        },
        SnapshotOptions {
            limits: SnapshotLimits {
                update_bytes: 51,
                ..options.limits
            },
            ..options
        },
    ] {
        assert_eq!(
            snapshots.bind(second, rejected),
            Err(DeliveryError::Unavailable)
        );
    }

    let tight = SnapshotOptions {
        interval: Some(Duration::from_nanos(1)),
        max_age: Duration::from_nanos(1),
        ..options
    };

    assert_eq!(snapshots.bind(second, tight), Ok(40));
}

#[test]
fn should_replace_flush_select_and_invalidate_pending_values() {
    let limits = SnapshotLimits {
        keys: 4,
        bytes: 200,
        update_bytes: 50,
    };
    let options = SnapshotOptions {
        limits: SnapshotLimits {
            keys: 2,
            bytes: 60,
            update_bytes: 40,
        },
        interval: None,
        max_age: Duration::from_millis(100),
    };
    let mut snapshots = SnapshotStrategy::new(limits);
    let binding = BindingId::allocate().unwrap();

    snapshots.bind(binding, options).unwrap();

    let mut admission = StoreRecorder::default();

    snapshots
        .submit(
            DeliverySubmission {
                binding,
                key: 1,
                bytes: 40,
                now: Duration::ZERO,
            },
            &mut admission,
        )
        .unwrap();
    snapshots
        .submit(
            DeliverySubmission {
                binding,
                key: 1,
                bytes: 30,
                now: Duration::from_millis(1),
            },
            &mut admission,
        )
        .unwrap();

    let first = admission.stores[0].1;
    let replacement = admission.stores[1].1;

    assert_eq!(admission.stores[1].0, Some(first));
    assert_eq!(snapshots.stats().pending_bytes, 30);
    assert_eq!(snapshots.stats().pending_keys, 1);
    assert_eq!(snapshots.stats().replaced, 1);
    assert!(!snapshots.is_ready());

    let mut premature = Vec::new();

    snapshots.select(&mut |handle| {
        premature.push(handle);

        Selection::Accepted
    });
    assert_eq!(premature, Vec::new());
    assert_eq!(snapshots.stats().committed, 0);

    snapshots.flush(binding);
    assert!(snapshots.is_ready());

    let mut blocked = Vec::new();

    snapshots.select(&mut |handle| {
        blocked.push(handle);

        Selection::Blocked
    });
    assert_eq!(blocked, vec![replacement]);
    assert!(snapshots.is_ready());

    let mut selected = Vec::new();

    snapshots.select(&mut |handle| {
        selected.push(handle);

        Selection::Accepted
    });
    assert_eq!(selected, vec![replacement]);
    assert!(!snapshots.is_ready());
    assert_eq!(snapshots.stats().committed, 1);

    snapshots
        .submit(
            DeliverySubmission {
                binding,
                key: 2,
                bytes: 20,
                now: Duration::from_millis(2),
            },
            &mut admission,
        )
        .unwrap();

    let pending_handle = admission.stores.last().unwrap().1;

    assert_eq!(snapshots.invalidate(binding, 2), Some(pending_handle));
    assert_eq!(snapshots.invalidate(binding, 2), None);
    assert_eq!(snapshots.stats().invalidated, 1);
    assert_eq!(snapshots.stats().pending_bytes, 0);

    snapshots.release(binding);
    assert_eq!(
        snapshots.submit(
            DeliverySubmission {
                binding,
                key: 2,
                bytes: 10,
                now: Duration::from_millis(3),
            },
            &mut admission,
        ),
        Err(DeliveryError::Unavailable)
    );
}

#[test]
fn should_reject_overload_and_expired_unadvanced_submissions_without_storing() {
    let limits = SnapshotLimits {
        keys: 2,
        bytes: 60,
        update_bytes: 40,
    };
    let options = SnapshotOptions {
        limits,
        interval: None,
        max_age: Duration::from_millis(50),
    };
    let mut snapshots = SnapshotStrategy::new(limits);
    let binding = BindingId::allocate().unwrap();
    let unbound = BindingId::allocate().unwrap();

    snapshots.bind(binding, options).unwrap();

    let mut admission = StoreRecorder::default();
    let mut discarded = Vec::new();

    assert_eq!(
        snapshots.submit(
            DeliverySubmission {
                binding: unbound,
                key: 7,
                bytes: 10,
                now: Duration::ZERO,
            },
            &mut admission,
        ),
        Err(DeliveryError::Unavailable)
    );
    assert_eq!(
        snapshots.submit(
            DeliverySubmission {
                binding,
                key: 7,
                bytes: 41,
                now: Duration::ZERO,
            },
            &mut admission,
        ),
        Err(DeliveryError::Overload)
    );
    assert_eq!(admission.stores, Vec::new());

    snapshots
        .submit(
            DeliverySubmission {
                binding,
                key: 7,
                bytes: 40,
                now: Duration::ZERO,
            },
            &mut admission,
        )
        .unwrap();

    let first = admission.stores[0].1;

    assert_eq!(snapshots.deadline(), Some(Duration::from_millis(50)));

    assert_eq!(
        snapshots.submit(
            DeliverySubmission {
                binding,
                key: 7,
                bytes: 40,
                now: Duration::from_millis(50),
            },
            &mut admission,
        ),
        Err(DeliveryError::Unavailable)
    );
    snapshots.advance(Duration::from_millis(50), &mut |handle| {
        discarded.push(handle);
    });
    assert_eq!(discarded, vec![first]);
    assert_eq!(snapshots.stats().expired, 1);
    assert_eq!(snapshots.stats().pending_keys, 0);

    assert_eq!(
        snapshots.submit(
            DeliverySubmission {
                binding,
                key: 7,
                bytes: 40,
                now: Duration::from_millis(50),
            },
            &mut admission,
        ),
        Ok(())
    );
    assert_eq!(admission.stores.len(), 2);
    assert_eq!(admission.stores[1].0, None);
}
