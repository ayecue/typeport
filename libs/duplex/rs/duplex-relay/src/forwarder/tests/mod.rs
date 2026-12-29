use duplex_core::{ConnectionId, ErrorCode, FrameKind, Role};
use duplex_transport::frame::{BatchReader, CORE_MAJOR, Control, FrameReader, Route, SliceKey};
use typecast_binary::{BinaryReader, BinaryWriter};

use super::test_support::FrameBuffer;
use crate::forwarder::RelayForwarder;

#[test]
fn should_store_take_and_replace_pending_batches() {
    for (channel, role) in [(0, Role::Client), (u32::MAX, Role::Provider)] {
        let forwarder = RelayForwarder::new(channel, role);

        assert_eq!(forwarder.pending_bytes(), 0);
        assert!(!forwarder.has_pending());
        assert!(forwarder.take_batch().is_none());

        forwarder.store_batch(vec![1, 2, 3, 4]);
        assert!(forwarder.has_pending());
        assert_eq!(forwarder.pending_bytes(), 4);

        forwarder.store_batch(vec![9, 8]);
        assert_eq!(forwarder.pending_bytes(), 2);
        assert_eq!(forwarder.take_batch(), Some(vec![9, 8]));
        assert!(!forwarder.has_pending());
        assert_eq!(forwarder.pending_bytes(), 0);
        assert!(forwarder.take_batch().is_none());
    }
}

#[test]
fn should_encode_close_batch_with_opposite_role_route_and_reused_buffer() {
    let connection = ConnectionId::new(77).unwrap();
    let forwarder = RelayForwarder::new(42, Role::Client);
    let mut batch = BinaryWriter::default();

    batch.write_raw(&[0xff, 0xee, 0xdd]);

    let bytes = forwarder
        .encode_close_batch(&mut batch, connection, ErrorCode::Timeout)
        .expect("close batch encodes");

    assert_eq!(batch.as_slice(), bytes.as_slice());

    let mut reader = BatchReader::new(&bytes).expect("batch header decodes");

    assert!(reader.is_current_core());

    let slice = reader.next().expect("one slice").expect("slice decodes");

    assert_eq!(
        slice.key,
        SliceKey::NoAlias(Route {
            from: Role::Provider,
            channel: 42,
            connection: Some(connection),
        })
    );
    assert!(reader.next().is_none());

    let mut frames = FrameReader::new(&bytes, slice.frames.clone());
    let raw = frames.read_raw().unwrap().expect("close frame present");

    assert_eq!(
        FrameKind::try_from(u32::from(raw.kind)),
        Ok(FrameKind::Close)
    );

    let control = Control::read(
        FrameKind::Close,
        &mut BinaryReader::new(&bytes[raw.payload]),
    )
    .expect("close control decodes");

    assert_eq!(
        control,
        Control::Close {
            reason: ErrorCode::Timeout,
        }
    );
    assert!(frames.read_raw().unwrap().is_none());
}

#[test]
fn should_encode_inbound_slices_using_exact_frame_ranges_and_routes() {
    let first = FrameBuffer::from_controls(&[Control::Ping]);
    let second = FrameBuffer::from_controls(&[Control::Pong, Control::Ping]);
    let padded_first = FrameBuffer::from_padded(first.frame_bytes());
    let padded_second = FrameBuffer::from_padded(second.frame_bytes());
    let conn_a = ConnectionId::new(10);

    for role in [Role::Client, Role::Provider] {
        let forwarder = RelayForwarder::new(9, role);
        let inputs = [
            padded_first.inbound(conn_a, CORE_MAJOR),
            padded_second.inbound(None, CORE_MAJOR),
        ];
        let encoded = forwarder
            .encode_inbound_slices(&mut BinaryWriter::default(), &inputs)
            .expect("inbound slices encode");

        let mut reader = BatchReader::new(&encoded).expect("batch decodes");

        assert!(reader.is_current_core());

        let first_slice = reader.next().unwrap().unwrap();

        assert_eq!(
            first_slice.key,
            SliceKey::NoAlias(Route {
                from: role.opposite(),
                channel: 9,
                connection: conn_a,
            })
        );
        assert_eq!(&encoded[first_slice.frames.clone()], first.frame_bytes());

        let second_slice = reader.next().unwrap().unwrap();

        assert_eq!(
            second_slice.key,
            SliceKey::NoAlias(Route {
                from: role.opposite(),
                channel: 9,
                connection: None,
            })
        );
        assert_eq!(&encoded[second_slice.frames.clone()], second.frame_bytes());
        assert!(reader.next().is_none());
    }
}
