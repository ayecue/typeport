use std::time::Duration;

use duplex_strategy::{Delivery, DeliveryError, FrameId, Strategy};
use duplex_strategy_snapshot::{DeliveryPolicy, Proposal, SnapshotStats};

use crate::support::fixture::SnapshotFixture;

#[test]
fn should_replace_a_pending_value_in_its_position() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let first = fixture.submit(1, 10, 0).unwrap();
    let second = fixture.submit(2, 10, 0).unwrap();
    let replacement = fixture.submit(1, 20, 5).unwrap();

    assert_eq!(
        fixture.admission.stores.last(),
        Some(&(Some(first), replacement))
    );
    fixture.flush();
    assert_eq!(fixture.select_all(), [replacement, second]);
    assert_eq!(
        fixture.snapshots.stats(),
        SnapshotStats {
            replaced: 1,
            committed: 2,
            ..SnapshotStats::default()
        }
    );
}

#[test]
fn should_keep_a_replaced_value_eligible() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);

    fixture.submit(1, 10, 0).unwrap();
    fixture.flush();

    let replacement = fixture.submit(1, 10, 1).unwrap();

    fixture.submit(2, 10, 1).unwrap();
    assert!(fixture.snapshots.is_ready());
    assert_eq!(fixture.select_all(), [replacement]);
    assert!(!fixture.snapshots.is_ready());
}

#[test]
fn should_keep_the_pending_value_when_a_submission_is_refused() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let pending = [
        fixture.submit(1, 40, 0).unwrap(),
        fixture.submit(2, 30, 0).unwrap(),
        fixture.submit(3, 30, 0).unwrap(),
    ];
    let stats = fixture.snapshots.stats();

    for (key, bytes) in [(4, 1), (1, 41), (1, 51)] {
        assert_eq!(fixture.submit(key, bytes, 1), Err(DeliveryError::Overload));
    }

    fixture.admission.failure = Some(DeliveryError::Overload);
    assert_eq!(fixture.submit(1, 40, 1), Err(DeliveryError::Overload));

    assert_eq!(fixture.snapshots.stats(), stats);
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(100))
    );
    fixture.flush();
    assert_eq!(fixture.select_all(), pending);
}

#[test]
fn should_reject_proposals_that_break_the_binding_options() {
    let policies: [DeliveryPolicy; 5] = [
        |update| Proposal::Insert {
            deadline: Some(Duration::ZERO),
            expires: update.now + update.max_age,
        },
        |update| Proposal::Insert {
            deadline: None,
            expires: update.now,
        },
        |update| Proposal::Insert {
            deadline: None,
            expires: update.now + update.max_age + Duration::from_nanos(1),
        },
        |update| Proposal::Replace {
            handle: FrameId::allocate().unwrap(),
            expires: update.now + update.max_age,
        },
        |_| Proposal::Refuse,
    ];
    let errors = policies.map(|policy| {
        let mut fixture = SnapshotFixture::with_policy(policy);
        let error = fixture.submit(1, 10, 1).unwrap_err();

        assert_eq!(fixture.admission.stores.last(), None);
        assert_eq!(fixture.snapshots.stats(), SnapshotStats::default());

        error
    });

    assert_eq!(
        errors,
        [
            DeliveryError::Unavailable,
            DeliveryError::Unavailable,
            DeliveryError::Unavailable,
            DeliveryError::Unavailable,
            DeliveryError::Overload,
        ]
    );
}
