#[path = "support/backlog.rs"]
mod support;

use support::{Fixture, LIMIT};

use super::Backlog;

#[test]
fn should_keep_each_batch_until_the_client_has_it() {
    let mut backlog = Backlog::new(LIMIT);

    for batch in [[1], [2], [3]] {
        backlog.push(&batch);
    }

    backlog.acknowledge(1);

    assert_eq!(
        Fixture::collect_batches(&backlog, 0),
        [(2, vec![2]), (3, vec![3])]
    );
    assert_eq!(Fixture::collect_batches(&backlog, 2), [(3, vec![3])]);
    assert_eq!(backlog.last_sequence(), 3);
}

#[test]
fn should_write_each_batch_as_a_record_of_its_number_and_bytes() {
    let mut backlog = Backlog::new(LIMIT);

    backlog.push(&[7, 8]);
    for _ in 0..200 {
        backlog.push(&[]);
    }

    let (records, last_sequence) = backlog.collect_records(199).expect("it has records");

    assert_eq!(last_sequence, 201);
    assert_eq!(records, [2, 0xc8, 0x01, 2, 0xc9, 0x01]);

    let (first_records, _) = backlog.collect_records(0).expect("it has records");

    assert_eq!(first_records[..4], [3, 1, 7, 8]);
}

#[test]
fn should_overload_once_its_client_is_too_far_behind() {
    let mut backlog = Backlog::new(10);

    backlog.push(&[1, 2, 3]);
    backlog.push(&[4, 5]);
    backlog.acknowledge(1);

    let was_accepted = backlog.push(&[6; 5]);

    assert!(!was_accepted);
    assert!(backlog.is_overloaded());
    assert_eq!(Fixture::collect_batches(&backlog, 0), [(2, vec![4, 5])]);
}

#[test]
fn should_keep_its_records_once_it_moved_what_is_left_to_the_front() {
    let mut backlog = Backlog::new(usize::MAX);
    let large = vec![9; 100 * 1024];

    backlog.push(&large);
    backlog.push(&[1]);
    backlog.push(&[2]);

    backlog.acknowledge(1);

    assert_eq!(
        Fixture::collect_batches(&backlog, 1),
        [(2, vec![1]), (3, vec![2])]
    );

    let (records, last_sequence) = backlog.collect_records(2).expect("it has records");

    assert_eq!((records, last_sequence), (&[2, 3, 2][..], 3));
}

#[test]
fn should_stop_before_reusing_a_sequence_even_after_the_last_acknowledgement() {
    let mut backlog = Backlog::new(LIMIT);

    backlog.acknowledged = u64::MAX - 1;
    assert!(backlog.push(&[42]));
    assert_eq!(
        Fixture::collect_batches(&backlog, u64::MAX - 1),
        [(u64::MAX, vec![42])]
    );
    backlog.acknowledge(u64::MAX);
    assert_eq!(backlog.last_sequence(), u64::MAX);
    assert!(!backlog.push(&[43]));
    assert!(backlog.is_overloaded());
    assert_eq!(backlog.outstanding_bytes(), 0);
}
