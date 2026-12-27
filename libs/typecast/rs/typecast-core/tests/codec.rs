use typecast_core::{BorrowDecode, Codec, Decode, Encode, StringLayout};

use crate::support::{BorrowedPair, Byte, Settings, StrictByte, TestCodec, TestError};

#[test]
fn should_map_non_record_layouts_to_utf8_pair_and_record_layouts_to_their_members() {
    for layout in [StringLayout::Utf8, StringLayout::Utf16Le] {
        let (key, value) = layout.record_layouts();

        assert!(matches!(key, StringLayout::Utf8));
        assert!(matches!(value, StringLayout::Utf8));
    }

    let record = StringLayout::Record {
        key: &StringLayout::Utf16Le,
        value: &StringLayout::Utf8,
    };
    let (key, value) = record.record_layouts();

    assert!(matches!(key, StringLayout::Utf16Le));
    assert!(matches!(value, StringLayout::Utf8));

    let record = StringLayout::Record {
        key: &StringLayout::Utf8,
        value: &StringLayout::Utf16Le,
    };
    let (key, value) = record.record_layouts();

    assert!(matches!(key, StringLayout::Utf8));
    assert!(matches!(value, StringLayout::Utf16Le));
}

#[test]
fn should_run_default_layout_wrappers_as_the_plain_closure() {
    let mut writer = TestCodec::create_writer(Vec::new(), 4);

    let returned = TestCodec::write_with_layout(&mut writer, &StringLayout::Utf16Le, |writer| {
        writer.bytes.push(0x2a);

        "written"
    });

    assert_eq!(returned, "written");
    assert_eq!(TestCodec::into_bytes(writer), [0x2a]);

    let mut reader = TestCodec::create_reader(&[1, 2], 4, false);
    let read =
        TestCodec::read_with_layout(&mut reader, &StringLayout::Utf16Le, |reader| reader.take(1));

    assert_eq!(read, Ok(&[1][..]));
    assert_eq!(reader.bytes, [2]);
}

#[test]
fn should_encode_to_newest_minor_bytes_and_decode_verifying_the_reader_end() {
    let bytes = TestCodec::to_bytes(&Byte(0x42)).expect("a byte encodes");

    assert_eq!(bytes, [0x42, 0xff, 0xff]);
    assert_eq!(
        TestCodec::from_bytes::<Byte>(&[0x42, 0x01, 0x02]).expect("one byte and its minor"),
        Byte(0x42)
    );

    assert_eq!(
        TestCodec::from_bytes::<Byte>(&[0x42, 0x01, 0x02, 0x99]),
        Err(TestError::TrailingBytes(1))
    );
    assert_eq!(
        TestCodec::from_bytes::<Byte>(&[0x42, 0x01]),
        Err(TestError::EndOfInput)
    );
}

#[test]
fn should_create_readers_for_from_bytes_at_newest_minor_without_validation() {
    let settings = TestCodec::from_bytes::<Settings>(&[]).expect("no bytes are consumed");

    assert_eq!(
        settings,
        Settings {
            minor: u16::MAX,
            validates: false,
        }
    );
}

#[test]
fn should_forward_default_encode_append_through_the_bounded_buffer_and_writer_minor() {
    let (bytes, overflow) = TestCodec::encode_with_append(&Byte(9), 3);

    assert_eq!(bytes, [9, 7, 0]);
    assert_eq!(overflow, 0);

    assert_eq!(TestCodec::encode_with_append(&Byte(9), 2), (vec![], 3));
}

#[test]
fn should_share_the_bounded_destination_across_encode_append_items() {
    let items = [Byte(1), Byte(2), Byte(3)];
    let mut bytes = Vec::new();
    let mut overflow = 0;

    Byte::encode_append_items(
        &items,
        TestCodec::append_buffer(&mut bytes, 5, &mut overflow),
    )
    .expect("items encode");

    assert_eq!(bytes, [1, 7, 0]);
    assert_eq!(overflow, 9);
}

#[test]
fn should_forward_encode_for_shared_references_and_boxes() {
    let byte = Byte(5);
    let boxed = Box::new(Byte(6));
    let mut writer = TestCodec::create_writer(Vec::new(), 2);

    let reference = &byte;

    <&Byte as Encode<TestCodec>>::encode(&reference, &mut writer).expect("reference encodes");
    <Box<Byte> as Encode<TestCodec>>::encode(&boxed, &mut writer).expect("box encodes");

    assert_eq!(writer.bytes, [5, 2, 0, 6, 2, 0]);

    assert_eq!(
        TestCodec::encode_with_append(&reference, 3),
        (vec![5, 7, 0], 0)
    );
    assert_eq!(TestCodec::encode_with_append(&boxed, 3), (vec![6, 7, 0], 0));
}

#[test]
fn should_stop_default_encode_items_at_the_first_error_without_running_later_items() {
    let items = [StrictByte(7), StrictByte(0), StrictByte(9)];
    let mut writer = TestCodec::create_writer(Vec::new(), 1);

    let error = StrictByte::encode_items(&items, &mut writer).expect_err("zero fails");

    assert_eq!(error, TestError::Zero);
    assert_eq!(TestCodec::into_bytes(writer), [7, 0]);
    assert_eq!(TestCodec::to_bytes(&StrictByte(0)), Err(TestError::Zero));
}

#[test]
fn should_append_only_completed_items_before_an_encoding_error() {
    let mut bytes = vec![4];
    let mut overflow = 0;

    let error = StrictByte::encode_append_items(
        &[StrictByte(7), StrictByte(0), StrictByte(9)],
        TestCodec::append_buffer(&mut bytes, 10, &mut overflow),
    )
    .expect_err("zero fails to encode");

    assert_eq!(error, TestError::Zero);
    assert_eq!(bytes, [4, 7]);
    assert_eq!(overflow, 0);
}

#[test]
fn should_decode_exact_item_counts_without_overallocating_for_untrusted_capacities() {
    let mut empty_reader = TestCodec::create_reader(&[1], 1, false);
    let empty =
        Byte::decode_items(&mut empty_reader, 0, usize::MAX).expect("zero items always decode");

    assert_eq!(empty, []);
    assert_eq!(empty_reader.bytes, [1]);

    let mut reader = TestCodec::create_reader(&[1, 0, 0, 2, 0, 0, 3], 1, false);
    let items = Byte::decode_items(&mut reader, 2, usize::MAX).expect("two items decode");

    assert_eq!(items, [Byte(1), Byte(2)]);
    assert_eq!(reader.bytes, [3]);
}

#[test]
fn should_preserve_item_errors_and_reader_position_in_default_decode_items() {
    let mut reader = TestCodec::create_reader(&[1, 0, 0, 2, 0], 1, false);

    assert_eq!(
        Byte::decode_items(&mut reader, usize::MAX, 1),
        Err(TestError::EndOfInput)
    );
    assert_eq!(reader.bytes, [2, 0]);
}

#[test]
fn should_borrow_consecutive_pairs_from_the_input_slice() {
    let source = [11, 12, 13, 14, 15, 16];
    let mut reader = TestCodec::create_reader(&source, 4, false);
    let pairs =
        BorrowedPair::decode_ref_items(&mut reader, 2, usize::MAX).expect("two pairs decode");

    assert_eq!(pairs.len(), 2);
    assert_eq!(pairs[0].bytes.as_ptr_range(), source[..2].as_ptr_range());
    assert_eq!(pairs[1].bytes.as_ptr_range(), source[2..4].as_ptr_range());
    assert_eq!(reader.bytes, [15, 16]);
}

#[test]
fn should_stop_borrowed_decoding_at_an_incomplete_pair() {
    let mut reader = TestCodec::create_reader(&[11, 12, 13], 4, false);

    assert_eq!(
        BorrowedPair::decode_ref_items(&mut reader, 2, 0),
        Err(TestError::EndOfInput)
    );
    assert_eq!(reader.bytes, [13]);
}
