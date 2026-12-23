use support::{
    ANY_SIZE, FRAGMENT, OTHER, ROUTE, collect_frames, collect_payloads, flush_batches,
    take_batches, write,
};

#[path = "support/outbox.rs"]
mod support;

use typecast_binary::BinaryWriter;

use super::{MAX_BATCH_BYTES, MAX_BUFFERED_BYTES, MIN_FRAGMENT_BYTES, OutboxContainer};
use crate::channel::Bundle;
use crate::definition::{ErrorCode, FrameKind, Role};
use crate::error::Error;
use crate::frame::{BatchReader, FrameReader, Route, SliceKey};

#[test]
fn should_refuse_writes_once_it_holds_the_most_it_holds() {
    let mut outboxes = OutboxContainer::default();
    let full_payload = vec![0; MAX_BUFFERED_BYTES];

    write(&mut outboxes, ROUTE, Bundle::Common, &full_payload);

    let initial_unsent_len = outboxes.unsent_len();

    let write_result = outboxes.write(ROUTE, Bundle::Common, 0, ANY_SIZE, 0, |frames| {
        frames.write_raw(0, &[1])
    });

    assert_eq!(write_result, Err(Error::Rejection(ErrorCode::Overload)));
    assert_eq!(outboxes.unsent_len(), initial_unsent_len);
}

#[test]
fn should_refuse_writes_once_it_and_the_driver_hold_the_most_they_hold() {
    let write_results = [
        (0, MAX_BUFFERED_BYTES - 1),
        (0, MAX_BUFFERED_BYTES),
        (1024, usize::MAX),
    ]
    .map(|(pending_len, queued_bytes)| {
        let mut outboxes = OutboxContainer::default();

        if pending_len > 0 {
            write(&mut outboxes, ROUTE, Bundle::Common, &vec![0; pending_len]);
        }

        outboxes.write(ROUTE, Bundle::Common, 0, ANY_SIZE, queued_bytes, |frames| {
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
fn should_write_nothing_of_a_frame_past_the_most_a_frame_takes() {
    let mut outboxes = OutboxContainer::default();

    let write_result = outboxes.write(ROUTE, Bundle::Common, 0, 100, 0, |frames| {
        frames.write_raw(0, &[0; 100])
    });

    assert_eq!(write_result, Err(Error::Rejection(ErrorCode::Overload)));
    assert!(outboxes.is_empty());
}

#[test]
fn should_send_what_waits_past_a_full_batch_in_the_next_by_whole_frames() {
    let mut outboxes = OutboxContainer::default();
    let frame = vec![7; 1000];

    for _ in 0..200 {
        write(&mut outboxes, ROUTE, Bundle::Common, &frame);
    }

    let batches = take_batches(&mut outboxes);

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
fn should_send_a_frame_past_a_batch_in_fragments_that_fit_one() {
    let mut outboxes = OutboxContainer::default();
    let frame: Vec<u8> = (0..=u8::MAX).cycle().take(300_000).collect();

    write(&mut outboxes, ROUTE, Bundle::Common, &frame);

    let batches = take_batches(&mut outboxes);

    assert_eq!(batches.len(), 300_000 / MAX_BATCH_BYTES + 1);
    assert!(
        batches
            .iter()
            .all(|batch| batch.len() <= MAX_BATCH_BYTES + 16)
    );
    assert_eq!(collect_payloads(&batches, ROUTE.channel), [frame]);
}

#[test]
fn should_share_batches_with_other_channels_while_a_frame_goes_in_fragments() {
    let mut outboxes = OutboxContainer::default();
    let large = vec![1; 4 * MAX_BATCH_BYTES];
    let small = vec![2; 100];

    write(&mut outboxes, ROUTE, Bundle::Common, &large);
    write(&mut outboxes, OTHER, Bundle::Common, &small);

    let mut batch = BinaryWriter::new();

    assert!(outboxes.take_one(&mut batch));

    let first = batch.as_slice().to_vec();

    assert_eq!(
        collect_payloads(std::slice::from_ref(&first), OTHER.channel),
        [small]
    );
    assert!(first.len() <= MAX_BATCH_BYTES / 2 + MIN_FRAGMENT_BYTES);

    let remaining_batches = take_batches(&mut outboxes);
    let mut combined_batches = vec![first];

    combined_batches.extend(remaining_batches);
    assert_eq!(collect_payloads(&combined_batches, ROUTE.channel), [large]);
}

#[test]
fn should_split_a_forwarded_fragment_into_fragments_of_its_bytes() {
    let mut sender = OutboxContainer::default();
    let frame: Vec<u8> = (0..=u8::MAX).cycle().take(300_000).collect();

    write(&mut sender, ROUTE, Bundle::Common, &frame);

    let sender_frames = collect_frames(&take_batches(&mut sender), ROUTE.channel);

    assert!(sender_frames.iter().all(|(kind, _)| *kind == FRAGMENT));

    let mut relay = OutboxContainer::default();

    for (kind, payload) in &sender_frames {
        relay
            .write(ROUTE, Bundle::Common, 0, ANY_SIZE, 0, |frames| {
                frames.write_raw(*kind, payload)
            })
            .expect("the write fits the transport's buffer");
        write(&mut relay, OTHER, Bundle::Common, &[9; 100]);
    }

    let relay_batches = take_batches(&mut relay);

    assert!(
        collect_frames(&relay_batches, ROUTE.channel)
            .iter()
            .all(|(kind, payload)| *kind == FRAGMENT && payload[1] != FRAGMENT)
    );
    assert_eq!(collect_payloads(&relay_batches, ROUTE.channel), [frame]);
    assert_eq!(
        collect_payloads(&relay_batches, OTHER.channel).len(),
        sender_frames.len()
    );
}

#[test]
fn should_keep_the_frames_after_a_fragmented_one_in_their_order() {
    let mut outboxes = OutboxContainer::default();
    let large = vec![3; 2 * MAX_BATCH_BYTES];
    let trailing_payload = vec![4; 10];

    write(&mut outboxes, ROUTE, Bundle::Common, &large);
    write(&mut outboxes, ROUTE, Bundle::Common, &trailing_payload);

    let batches = take_batches(&mut outboxes);

    assert_eq!(
        collect_payloads(&batches, ROUTE.channel),
        [large, trailing_payload]
    );
}

#[test]
fn should_send_nothing_more_of_a_channel_after_its_first_frame_past_its_share() {
    let mut outboxes = OutboxContainer::default();
    let large = vec![5; MAX_BATCH_BYTES / 5 + 1000];
    let connected_route = Route {
        connection: crate::connection_id::ConnectionId::new(7),
        ..ROUTE
    };

    write(&mut outboxes, ROUTE, Bundle::Common, &large);
    write(&mut outboxes, connected_route, Bundle::Common, &[6; 10]);
    for channel in 2..=5 {
        let route = Route { channel, ..OTHER };

        write(&mut outboxes, route, Bundle::Common, &[7; 10]);
    }

    let mut batch = BinaryWriter::new();

    assert!(outboxes.take_one(&mut batch));

    assert_eq!(
        collect_payloads(&[batch.as_slice().to_vec()], ROUTE.channel),
        [large]
    );
}

#[test]
fn should_send_a_batch_of_each_bundle_in_one_pass_in_the_order_written() {
    let mut outboxes = OutboxContainer::default();

    for key in 1..=3u8 {
        write(&mut outboxes, ROUTE, Bundle::Key(key.into()), &[key]);
        write(&mut outboxes, OTHER, Bundle::Key(key.into()), &[10 + key]);
    }

    let batches = flush_batches(&mut outboxes);

    assert_eq!(batches.len(), 3);
    assert!(outboxes.is_empty());
    for (key, batch) in (1..=3u8).zip(&batches) {
        let batch = std::slice::from_ref(batch);

        assert_eq!(collect_payloads(batch, ROUTE.channel), [[key]]);
        assert_eq!(collect_payloads(batch, OTHER.channel), [[10 + key]]);
    }
}

#[test]
fn should_defer_later_bundles_until_the_fragmented_frame_finishes() {
    let mut outboxes = OutboxContainer::default();
    let large = vec![2; 150_000];
    write(&mut outboxes, ROUTE, Bundle::Key(1), &[1]);
    write(&mut outboxes, ROUTE, Bundle::Key(2), &large);
    write(&mut outboxes, ROUTE, Bundle::Key(3), &[3]);
    let mut batches = flush_batches(&mut outboxes);
    assert_eq!(batches.len(), 2);
    assert!(!outboxes.is_empty());
    batches.extend(take_batches(&mut outboxes));
    assert_eq!(
        collect_payloads(&batches, ROUTE.channel),
        [vec![1], large, vec![3]]
    );
}

#[test]
fn should_send_what_a_channel_wrote_after_another_bundle_in_the_next_pass() {
    let mut outboxes = OutboxContainer::default();

    write(&mut outboxes, ROUTE, Bundle::Common, &[1]);
    write(&mut outboxes, ROUTE, Bundle::Key(1), &[2]);
    write(&mut outboxes, ROUTE, Bundle::Common, &[3]);

    let first = flush_batches(&mut outboxes);
    let second = flush_batches(&mut outboxes);

    assert_eq!(collect_payloads(&first, ROUTE.channel), [[1], [2]]);
    assert_eq!(first.len(), 2);
    assert_eq!(collect_payloads(&second, ROUTE.channel), [[3]]);
    assert!(outboxes.is_empty());
}

#[test]
fn should_compact_complete_frames_and_a_fragment_after_commit() {
    let mut outboxes = OutboxContainer::default();
    let payloads = [
        vec![1; 40_000],
        vec![2; 40_000],
        vec![3; 40_000],
        vec![4; 120_000],
    ];

    for payload in &payloads {
        write(&mut outboxes, ROUTE, Bundle::Common, payload);
    }

    let batches = take_batches(&mut outboxes);

    assert_eq!(collect_payloads(&batches, ROUTE.channel), payloads);
}
