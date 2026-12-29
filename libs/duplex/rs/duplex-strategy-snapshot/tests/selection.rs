use duplex_strategy::{Delivery, DeliveryError, Selection, Strategy};
use duplex_strategy_snapshot::SnapshotStats;

use crate::support::fixture::SnapshotFixture;

#[test]
fn should_keep_blocked_values_and_stop_at_a_full_batch() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let blocked = fixture.submit(1, 10, 0).unwrap();
    let accepted = fixture.submit(2, 10, 0).unwrap();
    let refused = fixture.submit(3, 10, 0).unwrap();
    let mut visited = Vec::new();

    fixture.flush();
    fixture.snapshots.select(&mut |handle| {
        visited.push(handle);

        match visited.len() {
            1 => Selection::Blocked,
            2 => Selection::Accepted,
            _ => Selection::Full,
        }
    });

    assert_eq!(visited, [blocked, accepted, refused]);
    assert!(fixture.snapshots.is_ready());
    assert_eq!(fixture.select_all(), [blocked, refused]);
    assert_eq!(fixture.snapshots.stats().committed, 3);
}

#[test]
fn should_select_values_of_a_flushed_binding_alone() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let other = fixture.add_binding(SnapshotFixture::MANUAL);

    fixture.submit_to(other, 1, 10, 0).unwrap();

    let flushed = fixture.submit(1, 10, 0).unwrap();

    fixture.flush();
    assert_eq!(fixture.select_all(), [flushed]);
    assert_eq!(fixture.snapshots.stats().pending_keys, 1);
}

#[test]
fn should_remove_the_values_of_a_released_binding() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);
    let other = fixture.add_binding(SnapshotFixture::MANUAL);

    fixture.submit(1, 10, 0).unwrap();
    fixture.submit(2, 20, 0).unwrap();
    fixture.submit_to(other, 1, 30, 0).unwrap();
    fixture.flush();
    fixture.snapshots.release(fixture.binding);

    assert!(!fixture.snapshots.is_ready());
    assert_eq!(
        fixture.snapshots.stats(),
        SnapshotStats {
            pending_bytes: 30,
            pending_keys: 1,
            invalidated: 2,
            ..SnapshotStats::default()
        }
    );
    assert_eq!(fixture.submit(1, 10, 1), Err(DeliveryError::Unavailable));
}

#[test]
fn should_invalidate_the_current_value_of_a_key_once() {
    let mut fixture = SnapshotFixture::new(SnapshotFixture::MANUAL);

    fixture.submit(1, 10, 0).unwrap();

    let current = fixture.submit(1, 10, 1).unwrap();
    let binding = fixture.binding;

    assert_eq!(fixture.snapshots.invalidate(binding, 2), None);
    assert_eq!(fixture.snapshots.invalidate(binding, 1), Some(current));
    assert_eq!(fixture.snapshots.invalidate(binding, 1), None);
    assert_eq!(fixture.snapshots.stats().invalidated, 1);
    assert_eq!(fixture.snapshots.stats().pending_bytes, 0);
}
