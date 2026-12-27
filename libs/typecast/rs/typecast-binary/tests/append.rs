use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use typecast_binary::{Binary, BinaryWriter, EncodeFailure, Error};
use typecast_core::{Append, StringLayout};

use crate::support::values::FailingValue;

#[test]
fn should_discard_a_short_iterator_without_consuming_excess_input() {
    let mut bytes = vec![42];
    let mut overflow = 0;
    let mut output = Append::new(&mut bytes, 8, &mut overflow, 0, &StringLayout::Utf8);

    assert!(!output.write_iter(3, [1, 2].into_iter()));

    let mut input = [3, 4, 5].into_iter();

    assert!(output.write_iter(2, &mut input));
    assert_eq!(input.next(), Some(5));
    assert_eq!(bytes, [42, 3, 4]);
    assert_eq!(overflow, 0);
}

#[test]
fn should_append_nested_strings_with_their_individual_layouts() {
    type Record = BTreeMap<String, Vec<Option<String>>>;

    let mut writer = BinaryWriter::from_vec(vec![42]);

    writer.set_minor(3);

    let record = Record::from([("é".into(), vec![Some("東".into())])]);

    writer
        .append_with_layout::<Binary, _>(
            &record,
            &StringLayout::Record {
                key: &StringLayout::Utf8,
                value: &StringLayout::Utf16Le,
            },
        )
        .unwrap();
    assert_eq!(
        writer.as_slice(),
        [42, 1, 2, 0xc3, 0xa9, 1, 1, 2, 0x71, 0x67]
    );
}

#[test]
fn should_restore_the_writer_and_its_reservation_after_unwind() {
    let mut writer = BinaryWriter::with_capacity(512);

    writer.set_minor(7);
    writer.write_byte(42);

    let offset = writer.reserve_length();
    let allocation = writer.as_slice().as_ptr();

    let result =
        writer.append_with_layout::<Binary, _>(&FailingValue::Unavailable, &StringLayout::Utf16Le);

    assert!(matches!(
        result,
        Err(Error::Encode(EncodeFailure::Unavailable))
    ));
    assert_eq!(writer.as_slice(), [42, 0]);

    let panic = catch_unwind(AssertUnwindSafe(|| {
        writer.write_with_limit(256, |writer| {
            writer.append_with_layout::<Binary, _>(&FailingValue::Panic, &StringLayout::Utf16Le)
        })
    }))
    .unwrap_err();

    assert_eq!(panic.downcast_ref::<&str>(), Some(&"append failed"));
    assert_eq!(writer.as_slice().as_ptr(), allocation);
    assert_eq!(writer.minor(), 7);
    assert_eq!(writer.as_slice(), [42, 0]);
    writer.write_string("a").unwrap();
    writer.finish_reserved_length(offset).unwrap();
    assert_eq!(writer.as_slice(), [42, 2, 1, b'a']);
    writer.pad(300);
    assert_eq!(writer.len(), 304);
}

#[test]
fn should_write_the_shortest_length_as_the_reserved_width_changes() {
    let mut writer = BinaryWriter::new();
    let mut expected = BinaryWriter::new();

    for size in [0, 127, 128, 127, 0, 16_383, 16_384, 127, 128, 0, 1] {
        let body = vec![7; size];
        let offset = writer.reserve_length();

        writer.write_raw(&body);
        writer.finish_reserved_length(offset).unwrap();
        expected.write_bytes(&body).unwrap();
        assert_eq!(writer.as_slice(), expected.as_slice());
    }
}

#[test]
fn should_reject_a_short_reserved_length_after_an_overflow() {
    let mut writer = BinaryWriter::new();
    let result = writer.write_with_limit(4, |writer| {
        let offset = writer.reserve_length();

        writer.write_raw(&[7; 2]);
        writer.write_raw(&[7; 2]);

        assert!(matches!(
            writer.finish_reserved_length(offset),
            Err(Error::Encode(EncodeFailure::LengthOverflow))
        ));
    });

    assert_eq!(result.unwrap_err(), 5);
    assert_eq!(writer.as_slice(), [0, 7, 7]);
}

#[test]
fn should_report_codec_errors_before_the_size_of_an_abandoned_value() {
    let mut writer = BinaryWriter::from_vec(vec![42]);

    writer.set_minor(7);

    let result = writer.write_with_limit(128, |writer| {
        writer.append_with_layout::<Binary, _>(&FailingValue::Unavailable, &StringLayout::Utf16Le)
    });

    assert!(matches!(
        result,
        Ok(Err(Error::Encode(EncodeFailure::Unavailable)))
    ));
    assert_eq!(writer.as_slice(), [42]);
    writer.append("a").unwrap();
    assert_eq!(writer.as_slice(), [42, 1, b'a']);
}

#[test]
fn should_report_a_utf16_size_limit_at_the_enclosing_writer() {
    let mut writer = BinaryWriter::from_vec(vec![42]);
    let result = writer.write_with_limit(2, |writer| {
        writer.append_with_layout::<Binary, _>("東", &StringLayout::Utf16Le)
    });

    assert!(matches!(result, Err(4)));
    assert_eq!(writer.as_slice(), [42]);
}

#[test]
fn should_restore_the_enclosing_limit_when_an_overflowing_encoder_panics() {
    let mut writer = BinaryWriter::with_capacity(257);

    writer.set_minor(7);
    writer.write_byte(42);

    let result = writer.write_with_limit(256, |writer| {
        let panic = catch_unwind(AssertUnwindSafe(|| {
            writer.append_with_layout::<Binary, _>(&FailingValue::Overflow, &StringLayout::Utf16Le)
        }))
        .unwrap_err();

        assert_eq!(panic.downcast_ref::<&str>(), Some(&"overflow"));
        assert_eq!(writer.as_slice(), [42]);
        writer.write_raw(&[7; 256]);
    });

    assert_eq!(result, Ok(()));
    assert_eq!(writer.len(), 257);
}

#[test]
fn should_bound_direct_appends_and_discard_even_the_length_on_overflow() {
    let mut writer = BinaryWriter::with_capacity(8);

    writer.write_byte(42);

    let capacity = writer.bytes_mut().capacity();
    let bytes = vec![1_u8; 1024];
    let result = writer.write_with_limit(2, |writer| {
        writer.write_with_limit(2048, |writer| writer.append(&bytes))
    });

    assert!(matches!(result, Err(1027)));
    assert_eq!(writer.bytes_mut().capacity(), capacity);
    assert_eq!(writer.as_slice(), [42]);
    writer
        .write_with_limit(3, |writer| writer.append(&bytes[..2]))
        .unwrap()
        .unwrap();
    assert_eq!(writer.as_slice(), [42, 2, 1, 1]);
}

#[test]
fn should_reject_an_oversized_copy_before_growing_the_buffer() {
    let mut writer = BinaryWriter::with_capacity(8);

    writer.write_byte(42);

    let capacity = writer.bytes_mut().capacity();
    let result = writer.write_with_limit(2, |writer| writer.write_raw(&[1; 1024]));

    assert_eq!(result, Err(1025));
    assert_eq!(writer.bytes_mut().capacity(), capacity);
    assert_eq!(writer.as_slice(), [42]);
    writer.write_raw(&[1, 2, 3]);
    assert_eq!(writer.as_slice(), [42, 1, 2, 3]);
}
