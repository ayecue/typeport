use crate::Bundle;
use crate::definition::ErrorCode;
use crate::error::Error;
use crate::output::ordered::test_support::{ANY_SIZE, BatchFixture, ROUTE};
use crate::output::ordered::{MAX_BUFFERED_BYTES, OrderedStorage};

#[test]
fn should_report_busy_during_a_batch_write_and_read_both_counts_after_rollback() {
    let storage = std::cell::RefCell::new(OrderedStorage::default());

    assert_eq!(OrderedStorage::byte_counts(&storage), Ok((0, 0)));

    let result = storage
        .borrow_mut()
        .encode(ROUTE, Bundle::Common, 0, ANY_SIZE, |frames| {
            frames.write_raw(0, &[1])?;
            assert_eq!(OrderedStorage::byte_counts(&storage), Err(crate::Busy));

            Err(Error::Rejection(ErrorCode::Cancellation))
        });

    assert_eq!(result, Err(Error::Rejection(ErrorCode::Cancellation)));
    assert_eq!(OrderedStorage::byte_counts(&storage), Ok((0, 0)));
}

#[test]
fn should_reject_a_write_when_the_outbox_is_full() {
    let mut fixture = BatchFixture::default();
    let full_payload = vec![0; MAX_BUFFERED_BYTES];

    fixture.write(ROUTE, Bundle::Common, &full_payload);

    let initial_unsent_len = fixture.unsent_len();

    let write_result = fixture.try_write(ROUTE, Bundle::Common, ANY_SIZE, 0, |frames| {
        frames.write_raw(0, &[1])
    });

    assert_eq!(write_result, Err(Error::Rejection(ErrorCode::Overload)));
    assert_eq!(fixture.unsent_len(), initial_unsent_len);
}

#[test]
fn should_count_outbox_and_driver_bytes_against_one_capacity_limit() {
    let write_results = [
        (0, MAX_BUFFERED_BYTES - 1),
        (0, MAX_BUFFERED_BYTES),
        (1024, usize::MAX),
    ]
    .map(|(pending_len, queued_bytes)| {
        let mut fixture = BatchFixture::default();

        if pending_len > 0 {
            fixture.write(ROUTE, Bundle::Common, &vec![0; pending_len]);
        }

        fixture.try_write(ROUTE, Bundle::Common, ANY_SIZE, queued_bytes, |frames| {
            frames.write_raw(0, &[1])
        })
    });

    assert_eq!(
        write_results,
        [
            Ok(()),
            Err(Error::Rejection(ErrorCode::Overload)),
            Err(Error::Rejection(ErrorCode::Overload)),
        ]
    );
}

#[test]
fn should_discard_an_oversized_frame() {
    let mut fixture = BatchFixture::default();

    let write_result = fixture.try_write(ROUTE, Bundle::Common, 100, 0, |frames| {
        frames.write_raw(0, &[0; 100])
    });

    assert_eq!(write_result, Err(Error::Rejection(ErrorCode::Overload)));
    assert!(fixture.storage().is_empty());
}
