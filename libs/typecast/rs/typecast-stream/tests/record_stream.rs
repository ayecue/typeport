use typecast_core::StreamError;
use typecast_json::NewlineEnvelope;
use typecast_stream::{BufferPool, RecordStream};

use crate::support::{BinaryStream, MAX_RECORD_BYTES, collect_records, enclose_all};

#[test]
fn should_grow_geometrically_until_the_newline_limit() {
    const LIMIT: usize = 1024 * 1024;
    let mut stream = RecordStream::<NewlineEnvelope>::default().with_max_record_bytes(LIMIT);
    let mut capacities = Vec::new();

    for read in 0..LIMIT / 1024 {
        let capacity = read * 1024 + stream.prepare_read_target().len();

        if capacities.last() != Some(&capacity) {
            capacities.push(capacity);
        }

        stream
            .process(&[b'x'; 1024], |_| panic!("incomplete"))
            .unwrap();
    }

    assert!(capacities.len() <= 9, "{capacities:?}");
    assert_eq!(stream.prepare_read_target().len(), 1);

    let mut lengths = Vec::new();

    stream
        .process(b"\ny\n", |record| lengths.push(record.as_slice().len()))
        .unwrap();
    assert_eq!(lengths, [LIMIT, 1]);
    assert!(matches!(
        stream.process(&vec![b'x'; LIMIT + 1], |_| panic!("oversized")),
        Err(StreamError::RecordSize { .. })
    ));
}

#[test]
fn should_write_a_record_after_its_length() {
    let bytes = enclose_all(&[&[7, 8, 9]]);

    assert_eq!(bytes, [3, 7, 8, 9]);
}

#[test]
fn should_write_a_long_record_after_its_length_as_a_varuint() {
    let bytes = enclose_all(&[&[0; 300]]);

    assert_eq!(bytes[..2], [0xac, 0x04]);
    assert_eq!(bytes.len(), 302);
}

#[test]
fn should_read_back_the_records_of_one_read() {
    let bytes = enclose_all(&[&[1], &[], &[2, 3], &[4; 200]]);
    let records = collect_records(&mut BinaryStream::default(), &bytes);

    assert_eq!(records, Ok(vec![vec![1], vec![], vec![2, 3], vec![4; 200]]));
}

#[test]
fn should_count_only_the_bytes_of_an_incomplete_record_as_unread() {
    let bytes = enclose_all(&[&[1, 2, 3], &[4, 5]]);
    let mut stream = BinaryStream::default();

    stream.process(&bytes[..6], |_| {}).unwrap();
    assert_eq!(stream.unread_bytes(), 2);

    stream.process(&bytes[6..], |_| {}).unwrap();
    assert_eq!(stream.unread_bytes(), 0);
}

#[test]
fn should_wait_for_the_remainder_of_a_record_split_across_reads() {
    let bytes = enclose_all(&[&[1, 2, 3], &[4; 130]]);
    let mut stream = BinaryStream::default();
    let reads: Vec<_> = bytes
        .chunks(3)
        .map(|chunk| {
            collect_records(&mut stream, chunk)
                .expect("every chunk of the split records is processed")
        })
        .collect();
    let records: Vec<_> = reads.iter().flatten().cloned().collect();

    assert_eq!(records, [vec![1, 2, 3], vec![4; 130]]);
    assert_eq!(reads[1], [vec![1, 2, 3]]);
}

#[test]
fn should_wait_for_the_remainder_of_a_length_split_across_reads() {
    let bytes = enclose_all(&[&[5; 200]]);
    let mut stream = BinaryStream::default();
    let first =
        collect_records(&mut stream, &bytes[..1]).expect("the first length byte is processed");
    let remainder = collect_records(&mut stream, &bytes[1..])
        .expect("the remaining length and record bytes are processed");

    assert_eq!(first, Vec::<Vec<u8>>::new());
    assert_eq!(remainder, [vec![5; 200]]);
}

#[test]
fn should_reject_a_length_past_the_longest_record() {
    let records = collect_records(&mut BinaryStream::default(), &[0xef, 0xff, 0xff, 0xff]);

    assert!(matches!(records, Err(StreamError::RecordSize { .. })));
}

#[test]
fn should_limit_records_to_the_longest_length_a_header_frames() {
    let records = collect_records(
        &mut BinaryStream::default().with_max_record_bytes(usize::MAX),
        &[0xef, 0xff, 0xff],
    );

    assert!(matches!(records, Ok(records) if records.is_empty()));
}

#[test]
fn should_reject_a_length_of_more_than_four_bytes() {
    let records = collect_records(
        &mut BinaryStream::default(),
        &[0xf0, 0x00, 0x00, 0x00, 0x02],
    );

    assert!(matches!(
        records,
        Err(StreamError::HeaderSize { maximum: 4 })
    ));
}

#[test]
fn should_hand_out_records_without_copying_them_and_read_into_the_same_buffer_once_free() {
    let mut stream = BinaryStream::default();
    let first_record_address = {
        let mut first = None;

        stream
            .process(&enclose_all(&[&[1, 2]]), |record| first = Some(record))
            .expect("the record is read");

        first
            .expect("the stream emits the record")
            .as_slice()
            .as_ptr()
    };
    let mut second = None;

    stream
        .process(&enclose_all(&[&[3, 4]]), |record| second = Some(record))
        .expect("the record is read");

    let second = second.expect("the stream emits the record");

    assert_eq!(second.as_slice(), [3, 4]);
    assert_eq!(second.as_slice().as_ptr(), first_record_address);
}

#[test]
fn should_read_into_another_buffer_while_a_record_is_held() {
    let mut stream = BinaryStream::default();
    let mut slot = None;

    stream
        .process(&enclose_all(&[&[1; 100]]), |record| slot = Some(record))
        .expect("the record is read");

    let record = slot.expect("the stream emits the record");

    let mut later = Vec::new();

    for value in 2..=3 {
        stream
            .process(&enclose_all(&[vec![value; 40_000].as_slice()]), |record| {
                later.push(record.as_slice().to_vec());
            })
            .expect("the record is read");
    }

    assert_eq!(record.as_slice(), [1; 100]);
    assert_eq!(later, [vec![2; 40_000], vec![3; 40_000]]);
}

#[test]
fn should_read_a_record_longer_than_one_read() {
    let bytes = enclose_all(&[vec![9; 200_000].as_slice(), &[8]]);
    let mut stream = BinaryStream::default();
    let mut records = Vec::new();

    for chunk in bytes.chunks(50_000) {
        stream
            .process(chunk, |record| records.push(record.as_slice().to_vec()))
            .expect("every chunk is read");
    }

    assert_eq!(records, [vec![9; 200_000], vec![8]]);
}

#[test]
fn should_split_whole_records_sharing_their_buffer() {
    let input = BufferPool::default().copy(&enclose_all(&[&[1], &[], &[2; 300]]));
    let mut records = Vec::new();

    BinaryStream::split(&input, MAX_RECORD_BYTES, |record| records.push(record))
        .expect("the records split");

    let bytes: Vec<_> = records
        .iter()
        .map(|record| record.as_slice().to_vec())
        .collect();

    assert_eq!(bytes, [vec![1], vec![], vec![2; 300]]);
    assert_eq!(
        records[0].as_slice().as_ptr(),
        input.as_slice()[1..].as_ptr()
    );
}

#[test]
fn should_refuse_to_split_records_ending_inside_one() {
    let mut truncated_bytes = enclose_all(&[&[1, 2, 3]]);

    truncated_bytes.pop();

    let input = BufferPool::default().copy(&truncated_bytes);

    let split = BinaryStream::split(&input, MAX_RECORD_BYTES, |_| {});

    assert_eq!(split, Err(StreamError::Incomplete));
}

#[test]
fn should_read_little_at_first_and_more_after_each_read_that_filled_its_room() {
    let mut stream = BinaryStream::default();
    let mut sizes = Vec::new();

    for _ in 0..6 {
        let read_target = stream.prepare_read_target();

        sizes.push(read_target.len());

        let count = read_target.len();

        read_target.fill(0);
        stream
            .read(count, |_| {})
            .expect("the empty records are read");
    }

    assert_eq!(sizes, [4096, 8192, 16_384, 32_768, 65_536, 65_536]);
}

#[test]
fn should_keep_reading_little_while_its_reads_leave_room() {
    let mut stream = BinaryStream::default();
    let record = enclose_all(&[&[7; 100]]);
    let mut sizes = Vec::new();

    for _ in 0..3 {
        let read_target = stream.prepare_read_target();

        sizes.push(read_target.len());
        read_target[..record.len()].copy_from_slice(&record);
        stream
            .read(record.len(), |_| {})
            .expect("the record is read");
    }

    assert!(sizes.iter().all(|&size| size <= 4096), "{sizes:?}");
}

#[test]
fn should_not_preallocate_a_large_buffer_from_a_header_alone() {
    let mut stream = BinaryStream::default();
    let target = stream.prepare_read_target();

    assert_eq!(target.len(), 4096);
    target[..4].copy_from_slice(&[0x80, 0x80, 0x80, 2]);
    stream
        .read(4, |_| panic!("incomplete"))
        .expect("a partial large record is accepted");

    let unread = stream.unread_bytes();
    let next_target = stream.prepare_read_target().len();

    assert_eq!(unread, 4);
    assert!(
        unread + next_target <= 65_536,
        "expected <= 65536 bytes after 4-byte header, got {}",
        unread + next_target
    );
}

#[test]
fn should_keep_split_large_header_bounded_and_deliver_full_record() {
    const PAYLOAD_BYTES: usize = 4 * 1024 * 1024;
    let mut stream = BinaryStream::default();
    let framed = enclose_all(&[&vec![0x5a; PAYLOAD_BYTES]]);

    stream
        .process(&framed[..2], |_| panic!("incomplete"))
        .expect("first header half");
    stream
        .process(&framed[2..4], |_| panic!("incomplete"))
        .expect("second header half");

    let after_header = stream.unread_bytes() + stream.prepare_read_target().len();

    assert!(
        after_header <= 65_536,
        "expected <= 65536 bytes after split header, got {after_header}"
    );

    let mut received = Vec::new();

    for chunk in framed[4..].chunks(64 * 1024) {
        stream
            .process(chunk, |record| received.push(record.as_slice().len()))
            .expect("chunk delivery");
    }

    assert_eq!(received, [PAYLOAD_BYTES]);
    assert_eq!(stream.unread_bytes(), 0);
}
