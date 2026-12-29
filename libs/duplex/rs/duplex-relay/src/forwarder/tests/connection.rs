use duplex_core::{ConnectionId, ErrorCode, FrameKind};
use duplex_transport::frame::{Control, FrameEncoder};
use typecast_binary::BinaryWriter;

use crate::forwarder::test_support::FrameBuffer;
use crate::forwarder::{RelayClose, RelayForwarder};

#[test]
fn should_set_connection_from_route_once_and_override_with_ack() {
    let close = RelayClose::default();
    let first = ConnectionId::new(10).unwrap();
    let second = ConnectionId::new(20).unwrap();
    let from_ack = ConnectionId::new(30).unwrap();
    let ping = FrameBuffer::from_controls(&[Control::Ping]);
    let ack = FrameBuffer::from_controls(&[FrameBuffer::ack_control(from_ack)]);

    RelayForwarder::track_connection(&close, None, ping.bytes.as_ref(), ping.range.clone());
    assert_eq!(close.connection(), None);

    RelayForwarder::track_connection(&close, Some(first), ping.bytes.as_ref(), ping.range.clone());
    assert_eq!(close.connection(), Some(first));

    RelayForwarder::track_connection(
        &close,
        Some(second),
        ping.bytes.as_ref(),
        ping.range.clone(),
    );
    assert_eq!(close.connection(), Some(first));

    RelayForwarder::track_connection(&close, None, ack.bytes.as_ref(), ack.range.clone());
    assert_eq!(close.connection(), Some(from_ack));
}

#[test]
fn should_clear_connection_only_for_close_on_the_tracked_route() {
    let close = RelayClose::default();
    let tracked = ConnectionId::new(10).unwrap();
    let other = ConnectionId::new(11).unwrap();
    let close_batch = FrameBuffer::from_controls(&[Control::Close {
        reason: ErrorCode::ClosedChannel,
    }]);

    close.set_connection(Some(tracked));
    RelayForwarder::track_connection(
        &close,
        Some(other),
        close_batch.bytes.as_ref(),
        close_batch.range.clone(),
    );
    assert_eq!(close.connection(), Some(tracked));

    RelayForwarder::track_connection(
        &close,
        None,
        close_batch.bytes.as_ref(),
        close_batch.range.clone(),
    );
    assert_eq!(close.connection(), Some(tracked));

    RelayForwarder::track_connection(
        &close,
        Some(tracked),
        close_batch.bytes.as_ref(),
        close_batch.range.clone(),
    );
    assert_eq!(close.connection(), None);
}

#[test]
fn should_ignore_malformed_ack_and_stop_after_corrupt_trailing_frame() {
    let close = RelayClose::default();
    let tracked = ConnectionId::new(10).unwrap();
    let from_ack = ConnectionId::new(40).unwrap();

    close.set_connection(Some(tracked));

    let bad_ack = FrameBuffer::from_raw_frames(FrameKind::Ack.byte(), &[0xff]);

    RelayForwarder::track_connection(&close, None, bad_ack.bytes.as_ref(), bad_ack.range.clone());
    assert_eq!(close.connection(), Some(tracked));

    let mut writer = BinaryWriter::default();
    let mut encoder = FrameEncoder::new(&mut writer, BinaryWriter::NEWEST_MINOR);

    encoder
        .write_control(&FrameBuffer::ack_control(from_ack))
        .expect("ack encodes");

    let valid_end = writer.as_slice().len();

    writer.write_raw(&[FrameKind::Listen.byte()]);

    let all_bytes = writer.into_bytes();

    close.set_connection(None);
    RelayForwarder::track_connection(&close, None, all_bytes.as_slice(), 0..all_bytes.len());
    assert_eq!(close.connection(), Some(from_ack));
    assert!(valid_end < all_bytes.len());
}

#[test]
fn should_track_inbound_slices_in_sequence() {
    let close = RelayClose::default();
    let first_route = ConnectionId::new(50).unwrap();
    let second_route = ConnectionId::new(60).unwrap();
    let from_ack = ConnectionId::new(70).unwrap();

    let first = FrameBuffer::from_controls(&[Control::Ping]);
    let ack = FrameBuffer::from_controls(&[FrameBuffer::ack_control(from_ack)]);
    let slices = [
        first.inbound(Some(first_route), 1),
        ack.inbound(Some(second_route), 1),
    ];

    RelayForwarder::track_inbound(&close, &slices);
    assert_eq!(close.connection(), Some(from_ack));

    let closing = FrameBuffer::from_controls(&[Control::Close {
        reason: ErrorCode::ConnectionLoss,
    }]);
    let closing_slices = [closing.inbound(Some(from_ack), 1)];

    RelayForwarder::track_inbound(&close, &closing_slices);
    assert_eq!(close.connection(), None);
}
