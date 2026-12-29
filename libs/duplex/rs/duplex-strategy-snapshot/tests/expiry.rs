use std::time::Duration;

use duplex_strategy::{Delivery, DeliveryError, Selection, Strategy};
use duplex_strategy_snapshot::SnapshotStats;

use crate::support::fixture::SnapshotFixture;

#[test]
fn should_update_expiry_and_eligibility_during_a_partial_flush() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::TIMED);
    let first = fixture.submit(1, 10, 0).unwrap();

    fixture.submit(2, 10, 1).unwrap();

    let third = fixture.submit(3, 10, 2).unwrap();

    fixture.flush();
    fixture.snapshots.select(&mut |handle| {
        if handle == first {
            Selection::Accepted
        } else {
            Selection::Full
        }
    });
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(101))
    );

    let replacement = fixture.submit(2, 20, 3).unwrap();

    fixture.snapshots.select(&mut |handle| {
        if handle == third {
            Selection::Accepted
        } else {
            Selection::Blocked
        }
    });
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(103))
    );
    assert_eq!(fixture.snapshots.stats().pending_bytes, 20);

    let next = fixture.submit(4, 10, 4).unwrap();

    assert_eq!(fixture.select_all(), [replacement]);
    assert!(!fixture.snapshots.is_ready());
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(44))
    );
    assert_eq!(fixture.advance(44), []);
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(104))
    );
    assert_eq!(fixture.select_all(), [next]);
    assert_eq!(fixture.snapshots.deadline(), None);
}

#[test]
fn should_clear_the_interval_after_the_last_flushed_key_is_selected() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::TIMED);
    let first = fixture.submit(1, 10, 0).unwrap();
    let second = fixture.submit(2, 10, 0).unwrap();

    fixture.flush();

    let pending = fixture.submit(3, 10, 1).unwrap();

    assert_eq!(
        fixture.snapshots.invalidate(fixture.binding, 3),
        Some(pending)
    );
    fixture.snapshots.select(&mut |handle| {
        if handle == first {
            Selection::Accepted
        } else {
            Selection::Full
        }
    });
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(41))
    );
    assert_eq!(fixture.select_all(), [second]);
    assert_eq!(fixture.snapshots.deadline(), None);
}

#[test]
fn should_store_a_key_at_a_new_position_when_it_expires_exactly_now() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let expired = fixture.submit(1, 10, 0).unwrap();
    let pending = fixture.submit(2, 10, 1).unwrap();

    fixture.flush();
    assert_eq!(fixture.advance(99), []);
    assert_eq!(fixture.advance(100), [expired]);

    let stored = fixture.submit(1, 20, 100).unwrap();

    assert_eq!(fixture.admission.stores.last(), Some(&(None, stored)));
    assert_eq!(
        fixture.snapshots.stats(),
        SnapshotStats {
            pending_bytes: 30,
            pending_keys: 2,
            expired: 1,
            ..SnapshotStats::default()
        }
    );
    assert_eq!(fixture.select_all(), [pending]);
    fixture.flush();
    assert_eq!(fixture.select_all(), [stored]);
}

#[test]
fn should_require_an_advance_before_an_expired_key_is_submitted() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);

    fixture.submit(1, 10, 0).unwrap();
    assert_eq!(fixture.submit(1, 10, 100), Err(DeliveryError::Unavailable));
    assert_eq!(fixture.admission.stores.len(), 1);

    fixture.advance(100);
    assert!(fixture.submit(1, 10, 100).is_ok());
}

#[test]
fn should_report_the_earliest_deadline_of_the_bindings() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let timed_binding = fixture.add_binding(SnapshotFixture::TIMED);
    let manual = fixture.submit(1, 10, 0).unwrap();

    fixture.submit_to(timed_binding, 1, 10, 10).unwrap();

    let timed = fixture.submit_to(timed_binding, 1, 10, 20).unwrap();

    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(50))
    );
    assert_eq!(fixture.advance(49), []);
    assert!(!fixture.snapshots.is_ready());

    assert_eq!(fixture.advance(50), []);
    assert!(fixture.snapshots.is_ready());
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(100))
    );

    assert_eq!(fixture.advance(100), [manual]);
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(120))
    );
    assert_eq!(fixture.select_all(), [timed]);
    assert_eq!(fixture.snapshots.deadline(), None);
}

#[test]
fn should_restart_the_interval_once_a_binding_is_empty() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::TIMED);

    fixture.submit(1, 10, 0).unwrap();
    fixture.snapshots.invalidate(fixture.binding, 1).unwrap();
    assert_eq!(fixture.snapshots.deadline(), None);

    fixture.submit(1, 10, 30).unwrap();
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(70))
    );
}
