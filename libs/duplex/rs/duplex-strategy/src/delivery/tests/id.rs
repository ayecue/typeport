use std::collections::HashSet;
use std::thread;

use super::{BindingId, FrameId, IdAllocator};
use crate::DeliveryError;

#[test]
fn should_fail_once_the_sequence_is_exhausted() {
    let ids = IdAllocator::new(u64::MAX - 1);

    assert_eq!(ids.allocate(), Ok(u64::MAX - 1));
    assert_eq!(ids.allocate(), Err(DeliveryError::Overload));
    assert_eq!(ids.allocate(), Err(DeliveryError::Overload));
}

#[test]
fn should_allocate_unique_ids_across_threads() {
    static IDS: IdAllocator = IdAllocator::new(1);

    let threads: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(|| {
                (0..1000)
                    .map(|_| IDS.allocate().unwrap())
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let ids: HashSet<_> = threads
        .into_iter()
        .flat_map(|thread| thread.join().unwrap())
        .collect();

    assert_eq!(ids, (1..=4000).collect());
}

#[test]
fn should_share_one_sequence_between_bindings_and_frames() {
    let binding = BindingId::allocate().unwrap();
    let frame = FrameId::allocate().unwrap();
    let next_binding = BindingId::allocate().unwrap();

    assert!(binding.0 < frame.0);
    assert!(frame.0 < next_binding.0);
}
