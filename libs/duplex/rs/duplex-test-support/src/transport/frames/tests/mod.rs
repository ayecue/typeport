use std::panic::{self, AssertUnwindSafe};

use crate::frames::{AliasTable, CORE, Key, Slice};
use crate::test_support::FrameFixture;

#[test]
fn should_roundtrip_every_frame_variant_in_multi_and_empty_frame_slices() {
    let slice = FrameFixture::route_slice(0x1122_3344, 0x5566_7788, FrameFixture::all_frames());
    let encoded = slice.encode();

    assert_eq!(Slice::decode(&encoded), slice);

    let empty = FrameFixture::route_slice(u32::MAX, 0, Vec::new());

    assert_eq!(Slice::decode(&empty.encode()), empty);
}

#[test]
fn should_encode_varuints_at_every_shift_boundary() {
    let cases: [(u64, &[u8]); 7] = [
        (0, &[0]),
        (1, &[1]),
        (127, &[127]),
        (128, &[128, 1]),
        (129, &[129, 1]),
        (16_383, &[255, 127]),
        (16_384, &[128, 128, 1]),
    ];

    for (value, expected) in cases {
        let mut bytes = Vec::new();

        Slice::write_varuint(&mut bytes, value);
        assert_eq!(bytes, expected);
    }

    let mut maximum = Vec::new();

    Slice::write_varuint(&mut maximum, u64::MAX);
    assert_eq!(maximum.len(), 10);
    assert_eq!(maximum[..9], [0xff; 9]);
    assert_eq!(maximum[9], 0x01);
}

#[test]
fn should_resolve_aliases_from_announcements_and_reject_unannounced_aliases() {
    let announced = FrameFixture::route_slice(10, 100, vec![crate::frames::Frame::Ping]);
    let via_alias = FrameFixture::route_slice(999, 999, vec![crate::frames::Frame::Pong]);
    let direct = FrameFixture::route_slice(30, 300, vec![crate::frames::Frame::Listen]);

    let bytes = Slice::encode_slices(
        CORE,
        &[
            (Key::Announcement(3), announced.clone()),
            (Key::Alias(3), via_alias.clone()),
            (Key::Route, direct.clone()),
        ],
    );

    let mut table = AliasTable::default();
    let keyed = table.read_with_keys(&bytes);

    assert_eq!(keyed.len(), 3);
    assert_eq!(keyed[0].0, Key::Announcement(3));
    assert_eq!(keyed[1].0, Key::Alias(3));
    assert_eq!(keyed[2].0, Key::Route);
    assert_eq!(keyed[0].1, announced);
    assert_eq!(keyed[1].1.channel, 10);
    assert_eq!(keyed[1].1.connection, 100);
    assert_eq!(keyed[1].1.frames, via_alias.frames);
    assert_eq!(keyed[2].1, direct);

    let slices_only = table.read(&bytes);

    assert_eq!(slices_only.len(), 3);
    assert_eq!(slices_only[1].channel, 10);

    let orphan_bytes = Slice::encode_slices(CORE, &[(Key::Alias(4), direct)]);
    let result = panic::catch_unwind(AssertUnwindSafe(|| {
        AliasTable::default().read(&orphan_bytes);
    }));

    assert!(result.is_err());
}
