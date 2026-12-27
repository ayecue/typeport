use std::time::Duration;

use duplex_core::ErrorCode;
use duplex_provider_strategy::Sender as _;
use duplex_provider_strategy_snapshot::SnapshotExt;
use duplex_strategy::DeliveryStatus;
use duplex_test_support::Memory;
use duplex_test_support::fixtures::tracking_client::Observer;
use duplex_test_support::fixtures::tracking_provider::{Status, Tracker};

use crate::support::SnapshotFixtures;

#[test]
fn should_store_replace_invalidate_and_flush_snapshots_on_active_session() {
    let (observer, tracker, queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let sender = tracker.sender().expect("connected tracker has sender");
    let cloned = sender.clone();

    assert!(sender.session().is_ok());
    assert!(cloned.session().is_ok());

    sender
        .register_snapshots(SnapshotFixtures::limits())
        .expect("snapshot limits register");

    let binding = sender
        .bind_snapshot::<Status<'_>>(SnapshotFixtures::options())
        .expect("status snapshot binds");

    assert_eq!(
        binding
            .submit(&SnapshotFixtures::status("first", 7))
            .unwrap(),
        DeliveryStatus::Stored
    );
    assert_eq!(
        binding
            .submit(&SnapshotFixtures::status("updated", 7))
            .unwrap(),
        DeliveryStatus::Replaced
    );
    assert!(!binding.invalidate(99_999).unwrap());
    assert!(binding.invalidate(7).unwrap());
    assert!(!binding.invalidate(7).unwrap());

    binding.flush().unwrap();
    queue.run_tasks();
    queue.deliver();
    drop(observer);
}

#[test]
fn should_reject_invalid_snapshot_limits_and_zero_max_age_on_bind() {
    let (_observer, tracker, _queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let sender = tracker.sender().unwrap();

    let mut invalid_keys = SnapshotFixtures::options();

    invalid_keys.limits.keys = 0;
    assert!(sender.bind_snapshot::<Status<'_>>(invalid_keys).is_err());

    let mut invalid_relation = SnapshotFixtures::options();

    invalid_relation.limits.update_bytes = invalid_relation.limits.bytes + 1;
    assert!(
        sender
            .bind_snapshot::<Status<'_>>(invalid_relation)
            .is_err()
    );

    let mut zero_max_age = SnapshotFixtures::options();

    zero_max_age.max_age = Duration::ZERO;
    assert!(sender.bind_snapshot::<Status<'_>>(zero_max_age).is_err());

    sender
        .register_snapshots(SnapshotFixtures::limits())
        .unwrap();

    let mut zero_interval = SnapshotFixtures::options();

    zero_interval.interval = Some(Duration::ZERO);
    assert!(sender.bind_snapshot::<Status<'_>>(zero_interval).is_err());
}

#[test]
fn should_reject_submissions_and_session_reads_after_channel_closes() {
    let (_observer, tracker, _queue) = Memory::create_connected_pair::<Observer, Tracker>();
    let sender = tracker.sender().unwrap();

    sender
        .register_snapshots(SnapshotFixtures::limits())
        .unwrap();

    let binding = sender
        .bind_snapshot::<Status<'_>>(SnapshotFixtures::options())
        .unwrap();

    tracker.close(ErrorCode::ClosedChannel);

    assert!(sender.session().is_err());
    assert!(
        binding
            .submit(&SnapshotFixtures::status("late", 1))
            .is_err()
    );
    assert!(binding.invalidate(1).is_err());
    assert!(binding.flush().is_err());
}
