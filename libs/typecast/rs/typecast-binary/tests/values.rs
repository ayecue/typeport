use typecast_binary::{BinaryWriter, DecodeFailure, Error, Varuint};

use crate::support::values::{decode, encode};

#[test]
fn should_size_varuints_as_they_are_encoded() {
    let values = [0, 127, 128, 16_383, 16_384, u64::from(u32::MAX), u64::MAX];

    for value in values {
        let varuint = Varuint::new(value);
        let mut writer = BinaryWriter::new();

        writer.write_varuint(value);

        assert_eq!(varuint.as_bytes(), writer.into_bytes(), "{value}");
        assert_eq!(Varuint::measure(value), varuint.as_bytes().len(), "{value}");
    }

    assert_eq!(Varuint::new(16_384).as_bytes(), [0x80, 0x80, 1]);
    assert_eq!(Varuint::new(u64::MAX).as_bytes().len(), Varuint::MAX_BYTES);
}

#[test]
fn should_zigzag_signed_integers() {
    let encodings = [-1_i64, 1, -64, 64].map(|value| encode(&value));

    assert_eq!(encodings, [vec![1], vec![2], vec![127], vec![0x80, 1]]);
}

#[test]
fn should_reserve_no_more_than_the_input_holds_for_a_list() {
    let result = decode::<Vec<u64>>(&[0xff, 0xff, 0xff, 0xff, 0x0f]);

    assert_eq!(result, Err(Error::Decode(DecodeFailure::InputEnd)));
}

#[test]
fn should_reject_a_varint_beyond_64_bits() {
    let result = decode::<u64>(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02]);

    assert_eq!(result, Err(Error::Decode(DecodeFailure::IntegerOverflow)));
}

#[test]
fn should_prepend_the_field_position_to_an_invalid_value() {
    let error = Error::Invalid(typedef_core::ValidationError::new(
        typedef_core::Requirement::Pattern,
    ));

    let error_with_path = error.prepend_field_position(2).prepend_field_position(1);

    assert!(matches!(error_with_path, Error::Invalid(error) if error.path == [1, 2]));
}
