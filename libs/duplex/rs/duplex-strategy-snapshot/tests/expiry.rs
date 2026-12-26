use std::time::Duration;

use duplex_strategy::{Delivery, DeliveryError, Strategy};
use duplex_strategy_snapshot::SnapshotStats;

use crate::support::fixture::SnapshotFixture;

#[test]
fn should_store_a_key_at_a_new_position_when_it_expires_exactly_now() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let expired = fixture.offer(1, 10, 0).unwrap();
    let pending = fixture.offer(2, 10, 1).unwrap();

    fixture.flush();
    assert_eq!(fixture.advance(99), []);
    assert_eq!(fixture.advance(100), [expired]);

    let stored = fixture.offer(1, 20, 100).unwrap();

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
fn should_require_an_advance_before_an_expired_key_is_offered() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);

    fixture.offer(1, 10, 0).unwrap();
    assert_eq!(fixture.offer(1, 10, 100), Err(DeliveryError::Unavailable));
    assert_eq!(fixture.admission.stores.len(), 1);

    fixture.advance(100);
    assert!(fixture.offer(1, 10, 100).is_ok());
}

#[test]
fn should_report_the_earliest_deadline_of_the_bindings() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let timed_binding = fixture.add_binding(SnapshotFixture::TIMED);
    let manual = fixture.offer(1, 10, 0).unwrap();

    fixture.offer_to(timed_binding, 1, 10, 10).unwrap();

    let timed = fixture.offer_to(timed_binding, 1, 10, 20).unwrap();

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

    fixture.offer(1, 10, 0).unwrap();
    fixture.snapshots.invalidate(fixture.binding, 1).unwrap();
    assert_eq!(fixture.snapshots.deadline(), None);

    fixture.offer(1, 10, 30).unwrap();
    assert_eq!(
        fixture.snapshots.deadline(),
        Some(Duration::from_millis(70))
    );
}
