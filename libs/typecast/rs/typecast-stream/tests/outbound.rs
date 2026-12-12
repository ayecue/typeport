use std::rc::Rc;

use typecast_stream::{OutboundPool, OutboundRecord};

#[test]
fn should_put_a_header_in_the_room_left_before_the_record() {
    let pool = Rc::new(OutboundPool::default());
    let mut record = OutboundRecord::new(vec![0, 0, 0, 7, 8], 3, &pool);
    let record_address = record.as_slice().as_ptr();

    record.prepend(&[1, 2]);
    assert_eq!(record.as_slice(), [1, 2, 7, 8]);
    assert_eq!(record.as_slice()[2..].as_ptr(), record_address);
}

#[test]
fn should_move_the_record_for_a_header_longer_than_its_room() {
    let mut record = OutboundRecord::from(vec![7, 8]);

    record.prepend(&[1, 2]);
    assert_eq!(record.as_slice(), [1, 2, 7, 8]);
}

#[test]
fn should_give_its_buffer_back_to_its_pool_when_dropped() {
    let pool = Rc::new(OutboundPool::default());
    let bytes = Vec::with_capacity(64);
    let buffer_address = bytes.as_ptr();

    drop(OutboundRecord::new(bytes, 0, &pool));

    let buffer = pool.take(0);

    assert_eq!(buffer.as_ptr(), buffer_address);
}

#[test]
fn should_keep_its_buffer_once_made_a_vec() {
    let pool = Rc::new(OutboundPool::default());
    let record = OutboundRecord::new(vec![0, 7, 8], 1, &pool);

    assert_eq!(record.into_vec(), [7, 8]);
    assert_eq!(pool.take(0).capacity(), 0);
}

#[test]
fn should_put_a_footer_after_the_record() {
    let mut record = OutboundRecord::from(vec![7, 8]);

    record.append(b"\n");
    assert_eq!(record.as_slice(), [7, 8, b'\n']);
}
