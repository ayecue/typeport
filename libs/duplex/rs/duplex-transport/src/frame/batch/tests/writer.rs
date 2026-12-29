#[path = "support/writer.rs"]
mod support;

use duplex_core::ConnectionId;
use support::BatchFixture;
use typecast_binary::BinaryWriter;

use crate::definition::{FrameKind, Role};
use crate::frame::{BatchWriter, CORE_MAJOR, LAST_FRAME, Route, SliceKey};

#[test]
fn should_read_the_slices_a_batch_was_written_with() {
    let route = Route {
        from: Role::Client,
        channel: u32::MAX,
        connection: ConnectionId::new(7),
    };
    let (first, first_last) =
        BatchFixture::encode_frames(&[(FrameKind::Ping, &[]), (FrameKind::Close, &[1])]);
    let (second, second_last) = BatchFixture::encode_frames(&[(FrameKind::Pong, &[2, 3])]);
    let mut batch = BinaryWriter::new();
    let mut writer = BatchWriter::new(&mut batch, CORE_MAJOR, 2).expect("the batch is written");

    writer
        .write_slice(SliceKey::Announcement(1, route), &first, first_last)
        .expect("the slice is written");
    writer
        .write_slice(SliceKey::Alias(1), &second, second_last)
        .expect("the slice is written");

    let ping = FrameKind::Ping.byte();
    let close = FrameKind::Close.byte();
    let pong = FrameKind::Pong.byte();

    assert_eq!(
        BatchFixture::read_slices(batch.as_slice()),
        [
            (
                SliceKey::Announcement(1, route),
                vec![(ping, vec![]), (close, vec![1])]
            ),
            (SliceKey::Alias(1), vec![(pong, vec![2, 3])]),
        ]
    );
}

#[test]
fn should_leave_out_the_lengths_the_batch_implies() {
    let route = Route {
        from: Role::Provider,
        channel: 1,
        connection: None,
    };
    let (frames, last) = BatchFixture::encode_frames(&[(FrameKind::Listen, &[])]);
    let mut batch = BinaryWriter::new();

    BatchWriter::new(&mut batch, CORE_MAJOR, 1)
        .and_then(|mut writer| writer.write_slice(SliceKey::NoAlias(route), &frames, last))
        .expect("the slice is written");

    let listening = FrameKind::Listen.byte();

    assert_eq!(
        batch.as_slice(),
        [
            [CORE_MAJOR, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0].as_slice(),
            &[listening | LAST_FRAME]
        ]
        .concat()
    );
}
