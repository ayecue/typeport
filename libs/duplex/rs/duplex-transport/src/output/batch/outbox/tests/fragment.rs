use duplex_strategy_batch::{MAX_BATCH_BYTES, MIN_FRAGMENT_BYTES};
use typecast_binary::BinaryWriter;

use crate::Bundle;
use crate::frame::{BatchReader, FrameReader, Route};
use crate::output::batch::test_support::{ANY_SIZE, BatchFixture, FRAGMENT, OTHER, ROUTE};

#[test]
fn should_defer_complete_frames_that_exceed_the_batch_limit() {
    let mut fixture = BatchFixture::default();
    let frame = vec![7; 1000];

    for _ in 0..200 {
        fixture.write(ROUTE, Bundle::Common, &frame);
    }

    let batches = fixture.take_batches();

    let mut frames = 0;

    for batch in &batches {
        for slice in BatchReader::new(batch).expect("the batch reads") {
            let slice = slice.expect("the slice reads");
            let mut reader = FrameReader::new(batch, slice.frames);

            while let Some(raw) = reader.read_raw().expect("the frames read") {
                assert_ne!(raw.kind, FRAGMENT);
                assert_eq!(&batch[raw.payload], &frame[..]);
                frames += 1;
            }
        }
    }

    assert_eq!(frames, 200);
    assert_eq!(batches.len(), 4);
    assert!(
        batches
            .iter()
            .all(|batch| batch.len() <= MAX_BATCH_BYTES + 16)
    );
}

#[test]
fn should_fragment_a_frame_that_exceeds_the_batch_limit() {
    let mut fixture = BatchFixture::default();
    let frame: Vec<u8> = (0..=u8::MAX).cycle().take(300_000).collect();

    fixture.write(ROUTE, Bundle::Common, &frame);

    let batches = fixture.take_batches();

    assert_eq!(batches.len(), 300_000 / MAX_BATCH_BYTES + 1);
    assert!(
        batches
            .iter()
            .all(|batch| batch.len() <= MAX_BATCH_BYTES + 16)
    );
    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        [frame]
    );
}

#[test]
fn should_share_batches_with_other_channels_during_fragmentation() {
    let mut fixture = BatchFixture::default();
    let large = vec![1; 4 * MAX_BATCH_BYTES];
    let small = vec![2; 100];

    fixture.write(ROUTE, Bundle::Common, &large);
    fixture.write(OTHER, Bundle::Common, &small);

    let mut batch = BinaryWriter::new();

    assert!(fixture.take_one(&mut batch));

    let first = batch.as_slice().to_vec();

    assert_eq!(
        BatchFixture::collect_payloads(std::slice::from_ref(&first), OTHER.channel),
        [small]
    );
    assert!(first.len() <= MAX_BATCH_BYTES / 2 + MIN_FRAGMENT_BYTES);

    let remaining_batches = fixture.take_batches();
    let mut combined_batches = vec![first];

    combined_batches.extend(remaining_batches);
    assert_eq!(
        BatchFixture::collect_payloads(&combined_batches, ROUTE.channel),
        [large]
    );
}

#[test]
fn should_split_a_forwarded_fragment_into_fragments_of_its_bytes() {
    let mut sender = BatchFixture::default();
    let frame: Vec<u8> = (0..=u8::MAX).cycle().take(300_000).collect();

    sender.write(ROUTE, Bundle::Common, &frame);

    let sender_frames = BatchFixture::collect_frames(&sender.take_batches(), ROUTE.channel);

    assert!(sender_frames.iter().all(|(kind, _)| *kind == FRAGMENT));

    let mut relay = BatchFixture::default();

    for (kind, payload) in &sender_frames {
        relay
            .try_write(ROUTE, Bundle::Common, ANY_SIZE, 0, |frames| {
                frames.write_raw(*kind, payload)
            })
            .expect("the write fits the transport's buffer");
        relay.write(OTHER, Bundle::Common, &[9; 100]);
    }

    let relay_batches = relay.take_batches();

    assert!(
        BatchFixture::collect_frames(&relay_batches, ROUTE.channel)
            .iter()
            .all(|(kind, payload)| *kind == FRAGMENT && payload[1] != FRAGMENT)
    );
    assert_eq!(
        BatchFixture::collect_payloads(&relay_batches, ROUTE.channel),
        [frame]
    );
    assert_eq!(
        BatchFixture::collect_payloads(&relay_batches, OTHER.channel).len(),
        sender_frames.len()
    );
}

#[test]
fn should_preserve_frame_order_after_fragmentation() {
    let mut fixture = BatchFixture::default();
    let large = vec![3; 2 * MAX_BATCH_BYTES];
    let trailing_payload = vec![4; 10];

    fixture.write(ROUTE, Bundle::Common, &large);
    fixture.write(ROUTE, Bundle::Common, &trailing_payload);

    let batches = fixture.take_batches();

    assert_eq!(
        BatchFixture::collect_payloads(&batches, ROUTE.channel),
        [large, trailing_payload]
    );
}

#[test]
fn should_stop_after_the_first_frame_that_exceeds_the_channel_share() {
    let mut fixture = BatchFixture::default();
    let large = vec![5; MAX_BATCH_BYTES / 5 + 1000];
    let connected_route = Route {
        connection: duplex_core::ConnectionId::new(7),
        ..ROUTE
    };

    fixture.write(ROUTE, Bundle::Common, &large);
    fixture.write(connected_route, Bundle::Common, &[6; 10]);
    for channel in 2..=5 {
        let route = Route { channel, ..OTHER };

        fixture.write(route, Bundle::Common, &[7; 10]);
    }

    let mut batch = BinaryWriter::new();

    assert!(fixture.take_one(&mut batch));

    assert_eq!(
        BatchFixture::collect_payloads(&[batch.as_slice().to_vec()], ROUTE.channel),
        [large]
    );
}
