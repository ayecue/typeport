use duplex_core::Role;
use duplex_transport::{Driver, Submission};
use typecast_stream::OutboundRecord;

use crate::test_support::FrameFixture;
use crate::{Memory, MemoryQueue};

#[test]
fn should_track_pausing_stalling_and_deferred_completion_per_role() {
    let (client, provider, queue) = Memory::create_transports();

    assert_eq!(queue.deliver(), 0);
    assert!(!queue.step());
    assert!(!queue.is_paused(Role::Client));
    assert!(!queue.is_paused(Role::Provider));

    client.driver().pause();
    assert!(queue.is_paused(Role::Client));
    assert!(!queue.is_paused(Role::Provider));
    client.driver().resume();
    assert!(!queue.is_paused(Role::Client));

    queue.stall(Role::Client, 128);
    assert_eq!(client.driver().queued_bytes(), 128);
    assert_eq!(provider.driver().queued_bytes(), 0);
    queue.stall(Role::Provider, 64);
    assert_eq!(provider.driver().queued_bytes(), 64);
    queue.resume(Role::Client);
    assert_eq!(client.driver().queued_bytes(), 0);
    assert_eq!(provider.driver().queued_bytes(), 64);
    queue.resume(Role::Provider);

    let batch = FrameFixture::ping_batch();
    let first = client
        .driver()
        .submit(OutboundRecord::from(batch.clone()), 7);

    assert!(matches!(first, Submission::Complete));
    assert_eq!(client.driver().sequence(), 7);

    queue.defer_completion(Role::Client);

    let deferred = client.driver().submit(OutboundRecord::from(batch), 8);

    assert!(matches!(deferred, Submission::Pending));
    queue.deliver();
    client.driver().complete_write();
}

#[test]
fn should_buffer_and_drain_batches_without_consuming_on_peek_and_seal_slices() {
    let unattached = MemoryQueue::default();

    unattached.post(Role::Client, vec![9]);
    assert_eq!(unattached.queued_batches(), Vec::<Vec<u8>>::new());
    assert_eq!(unattached.take(), Vec::<Vec<u8>>::new());

    let (_client, _provider, queue) = Memory::create_transports();

    assert_eq!(queue.deliver_bytes(), Vec::<Vec<u8>>::new());

    let unsealed = FrameFixture::ping_batch();

    queue.post(Role::Client, unsealed);
    assert_eq!(queue.queued_batches().len(), 1);
    assert_eq!(queue.queued_batches().len(), 1);
    assert_eq!(queue.queued_slices().len(), 1);

    queue.seal();
    queue.post(Role::Provider, vec![1, 2, 3]);
    assert_eq!(queue.queued_batches().len(), 2);
    assert_eq!(queue.queued_slices().len(), 1);

    let peeked = queue.queued_batches();

    assert_eq!(peeked.len(), 2);
    assert_eq!(peeked[1], vec![1, 2, 3]);

    let taken = queue.take();

    assert_eq!(taken.len(), 2);
    assert_eq!(queue.take(), Vec::<Vec<u8>>::new());
    assert_eq!(queue.queued_batches(), Vec::<Vec<u8>>::new());
}
