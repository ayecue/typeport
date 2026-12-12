use typecast_stream::BufferPool;

#[test]
fn should_hand_out_a_copy_of_what_came_in() {
    let mut buffers = BufferPool::default();

    let record = buffers.copy(&[1, 2, 3]);

    assert_eq!(record.as_slice(), [1, 2, 3]);
}

#[test]
fn should_copy_into_the_same_buffer_once_nothing_holds_its_record() {
    let mut buffers = BufferPool::default();
    let first_record_address = buffers.copy(&[1, 2]).as_slice().as_ptr();

    let second = buffers.copy(&[3, 4]);

    assert_eq!(second.as_slice(), [3, 4]);
    assert_eq!(second.as_slice().as_ptr(), first_record_address);
}

#[test]
fn should_copy_into_another_buffer_while_a_record_is_held() {
    let mut buffers = BufferPool::default();
    let record = buffers.copy(&[1; 100]);

    let subsequent_records: Vec<_> = (2..=4).map(|value| buffers.copy(&[value; 10])).collect();

    assert_eq!(record.as_slice(), [1; 100]);

    let subsequent_record_bytes: Vec<_> = subsequent_records
        .iter()
        .map(|record| record.as_slice().to_vec())
        .collect();

    assert_eq!(
        subsequent_record_bytes,
        [vec![2; 10], vec![3; 10], vec![4; 10]]
    );
}

#[test]
fn should_hand_out_a_record_longer_than_its_buffers() {
    let mut buffers = BufferPool::default();
    let long_input: Vec<u8> = (0..=u8::MAX).cycle().take(200_000).collect();

    let record = buffers.copy(&long_input);

    assert_eq!(record.as_slice(), long_input);
}

#[test]
fn should_copy_into_a_larger_buffer_once_one_comes_in_too_large_for_the_one_kept() {
    let mut buffers = BufferPool::default();

    drop(buffers.copy(&[1; 10]));

    let larger_record_address = buffers.copy(&[2; 10_000]).as_slice().as_ptr();

    let subsequent_record = buffers.copy(&[3; 10]);

    assert_eq!(subsequent_record.as_slice(), [3; 10]);
    assert_eq!(subsequent_record.as_slice().as_ptr(), larger_record_address);
}
