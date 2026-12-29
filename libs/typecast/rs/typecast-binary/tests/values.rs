use typecast_binary::{Binary, BinaryReader, BinaryWriter, DecodeFailure, Error, Varuint};
use typecast_core::{BorrowDecode, Decode, Encode, ValidatedDecode};
use typedef_core::{Fixed32, Fixed64, Validation};

use crate::support::values::{decode, encode};

#[test]
fn should_validate_multibyte_text_across_block_boundaries() {
    for prefix in [0, 15, 31, 62, 63, 64, 127, 4095] {
        let text = format!("{}💡界é{}", "a".repeat(prefix), "β".repeat(128));
        let input = encode(&text);
        let mut reader = BinaryReader::new(&input);

        assert_eq!(reader.read_str().unwrap(), text);

        let mut invalid = input.clone();
        let start = input.len() - text.len() + prefix;

        invalid[start + 1] = 0xff;
        invalid.push(42);

        let mut reader = BinaryReader::new(&invalid);

        assert_eq!(
            reader.read_str(),
            Err(Error::Decode(DecodeFailure::InvalidUtf8))
        );
        assert_eq!(reader.read_byte().unwrap(), 42);
    }
}

#[test]
fn should_read_and_write_primitive_lists_as_consecutive_scalars() {
    fn check<T: Encode<Binary> + Decode<Binary> + for<'de> BorrowDecode<'de, Binary>>(items: &[T]) {
        let mut expected = BinaryWriter::new();
        let mut actual = BinaryWriter::with_capacity(1);

        expected.write_byte(7);
        actual.write_byte(7);
        expected.write_length(items.len()).unwrap();
        for item in items {
            item.encode(&mut expected).unwrap();
        }

        Encode::<Binary>::encode(items, &mut actual).unwrap();
        assert_eq!(actual.as_slice(), expected.as_slice());

        // Compare the bits, including NaN payloads, and keep a trailing byte
        // to catch any reads past the end of the list.
        let length = expected.len();

        expected.write_byte(42);

        let mut reader = BinaryReader::new(&expected.as_slice()[1..]);
        let mut borrowed = reader.clone();
        let owned = <Vec<T> as Decode<Binary>>::decode(&mut reader).unwrap();
        let by_ref = <Vec<T> as BorrowDecode<Binary>>::decode_ref(&mut borrowed).unwrap();

        assert_eq!(encode(&owned), &expected.as_slice()[1..length]);
        assert_eq!(encode(&by_ref), &expected.as_slice()[1..length]);
        assert_eq!(reader.read_byte().unwrap(), 42);
        assert_eq!(borrowed.read_byte().unwrap(), 42);
    }

    check::<f64>(&[]);
    check(&(u8::MIN..=u8::MAX).collect::<Vec<_>>());
    check(&(i8::MIN..=i8::MAX).collect::<Vec<_>>());
    check(&[-0.0, 1.25, f32::INFINITY, f32::from_bits(0xffc0_0123)]);
    check(&[
        -0.0,
        1.25,
        f64::NEG_INFINITY,
        f64::from_bits(0x7ff8_0000_0000_1234),
    ]);
    check(&[127_u32, 128, 16_384, u32::MAX]);
    check(&[Fixed32(0x1234_5678), Fixed32(u32::MAX)]);
    check(&[Fixed64(0x1234_5678_9abc_def0), Fixed64(u64::MAX)]);
    check(&[vec![1_u8, 2], vec![], vec![3; 128]]);

    // list<bool> is bit-packed (LSB-first)
    let bools = [true, false, true];
    let encoded_bools = encode(&bools.as_slice());

    assert_eq!(encoded_bools, [3, 0b0000_0101]);
    assert_eq!(decode::<Vec<bool>>(&encoded_bools), Ok(bools.to_vec()));
}

#[test]
fn should_stop_at_the_same_position_as_scalar_decoding_on_malformed_lists() {
    fn check<T: Decode<Binary> + for<'de> BorrowDecode<'de, Binary>>(bytes: &[u8]) {
        let mut scalar = BinaryReader::new(bytes);
        let mut list = scalar.clone();
        let mut borrowed = scalar.clone();
        let count = scalar.read_length().unwrap();
        let error = (0..count)
            .try_for_each(|_| T::decode(&mut scalar).map(drop))
            .unwrap_err();

        assert_eq!(
            <Vec<T> as Decode<Binary>>::decode(&mut list).err(),
            Some(error.clone())
        );
        assert_eq!(
            <Vec<T> as BorrowDecode<Binary>>::decode_ref(&mut borrowed).err(),
            Some(error)
        );
        assert_eq!(list.position(), scalar.position());
        assert_eq!(borrowed.position(), scalar.position());
    }

    check::<u8>(&[4, 1, 2]);
    check::<i8>(&[3, 127]);
    check::<f32>(&[2, 1, 2, 3, 4, 5]);
    check::<f64>(&[2, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    check::<Fixed32>(&[2, 0, 1, 2]);
    check::<Fixed64>(&[0xf7, 0xff, 0xff, 0xff, 0x1f, 0]);
    assert_eq!(
        decode::<Vec<bool>>(&[3, 0b0000_1000]),
        Err(Error::Decode(DecodeFailure::InvalidBoolean))
    );
    assert_eq!(
        decode::<Vec<bool>>(&[9, 0]),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );
}

#[test]
fn should_report_the_first_invalid_list_item_before_reading_later_items() {
    let validation = Validation::Items {
        min: 0,
        max: 3,
        item: &Validation::Integer { min: 0, max: 10 },
    };
    let mut reader = BinaryReader::new(&[3, 5, 11, 6]).with_validation(true);
    let mut borrowed = reader.clone();
    let error =
        <Vec<u8> as ValidatedDecode<Binary>>::decode_with_validation(&mut reader, &validation)
            .unwrap_err();

    assert!(matches!(&error, Error::Invalid(invalid) if invalid.path == [1]));
    assert_eq!(
        <Vec<u8> as BorrowDecode<Binary>>::decode_ref_with_validation(&mut borrowed, &validation),
        Err(error)
    );
    assert_eq!(reader.position(), 3);
    assert_eq!(borrowed.position(), 3);
}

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

    assert_eq!(Varuint::new(16_384).as_bytes(), [0xc0, 0x00, 0x02]);
    assert_eq!(Varuint::new(u64::MAX).as_bytes().len(), Varuint::MAX_BYTES);
}

#[test]
fn should_write_short_varuints_without_partial_output() {
    let mut writer = BinaryWriter::with_capacity(3);

    for value in 0..=16_384 {
        let expected = Varuint::new(u64::from(value));
        let length = expected.as_bytes().len();

        writer.clear();
        writer.write_byte(42);

        let result = writer.write_with_limit(length - 1, |writer| writer.write_u32(value));

        assert_eq!(result, Err(length + 1));
        assert_eq!(writer.as_slice(), [42]);

        let result = writer.write_with_limit(length, |writer| writer.write_u32(value));

        assert_eq!(result, Ok(()));
        assert_eq!(&writer.as_slice()[1..], expected.as_bytes());
    }
}

#[test]
fn should_zigzag_signed_integers() {
    let encodings = [-1_i64, 1, -64, 64].map(|value| encode(&value));

    assert_eq!(encodings, [vec![1], vec![2], vec![127], vec![0x80, 2]]);
}

#[test]
fn should_reserve_no_more_than_the_input_holds_for_a_list() {
    let result = decode::<Vec<u64>>(&[0xf7, 0xff, 0xff, 0xff, 0x1f]);

    assert_eq!(result, Err(Error::Decode(DecodeFailure::InputEnd)));
}

#[test]
fn should_reject_a_varint_beyond_64_bits() {
    // Non-canonical overlong 9-byte encoding of 0
    let result = decode::<u64>(&[0xff, 0, 0, 0, 0, 0, 0, 0, 0]);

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

#[test]
fn should_round_trip_prefix_varint_boundaries_and_reject_non_canonical_encodings() {
    let boundaries: &[(u64, usize)] = &[
        (0, 1),
        ((1 << 7) - 1, 1),
        (1 << 7, 2),
        ((1 << 14) - 1, 2),
        (1 << 14, 3),
        ((1 << 21) - 1, 3),
        (1 << 21, 4),
        ((1 << 28) - 1, 4),
        (1 << 28, 5),
        ((1 << 35) - 1, 5),
        (1 << 35, 6),
        ((1 << 42) - 1, 6),
        (1 << 42, 7),
        ((1 << 49) - 1, 7),
        (1 << 49, 8),
        ((1 << 56) - 1, 8),
        (1 << 56, 9),
        (u64::MAX, 9),
    ];

    for &(value, expected_len) in boundaries {
        let bytes = encode(&value);

        assert_eq!(bytes.len(), expected_len, "value={value}");
        assert_eq!(Varuint::measure(value), expected_len, "value={value}");
        assert_eq!(decode::<u64>(&bytes), Ok(value), "value={value}");
    }

    // Overlong encodings for every multi-byte prefix length (2..=9) representing 0.
    let overlongs: &[&[u8]] = &[
        &[0x80, 0x00],
        &[0xc0, 0x00, 0x00],
        &[0xe0, 0x00, 0x00, 0x00],
        &[0xf0, 0x00, 0x00, 0x00, 0x00],
        &[0xf8, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0xfc, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0xfe, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];

    for bytes in overlongs {
        assert_eq!(
            decode::<u64>(bytes),
            Err(Error::Decode(DecodeFailure::IntegerOverflow)),
            "bytes={bytes:02x?}"
        );
    }
}

#[test]
fn should_pack_nullable_bool_and_presence_lists_and_reject_invalid_bits() {
    let nullable_bools = vec![None, Some(false), Some(true), None, Some(true)];
    let bytes = encode(&nullable_bools);

    // count=5, 00=null, 10=false, 11=true => byte0=(0 | 2<<2 | 3<<4 | 0<<6)=0x38, byte1=(3)=0x03
    assert_eq!(bytes, [5, 0x38, 0x03]);
    assert_eq!(
        decode::<Vec<Option<bool>>>(&bytes),
        Ok(nullable_bools.clone())
    );

    // Reject code 0b01 (present=0, value=1) in list<bool?>
    assert_eq!(
        decode::<Vec<Option<bool>>>(&[1, 0b01]),
        Err(Error::Decode(DecodeFailure::InvalidBoolean))
    );
    // Reject non-zero trailing padding in list<bool?>
    assert_eq!(
        decode::<Vec<Option<bool>>>(&[1, 0b0100]),
        Err(Error::Decode(DecodeFailure::InvalidBoolean))
    );

    // Presence bitset for list<u16?>
    let nullable_ints: Vec<Option<u16>> = vec![Some(10), None, Some(300), None, None, Some(7)];
    let bytes = encode(&nullable_ints);

    // count=6, presence byte=0b0010_0101 (0x25), then 10 (0x0a), 300 (0xac, 0x04), 7 (0x07)
    assert_eq!(bytes, [6, 0x25, 10, 0xac, 0x04, 7]);
    assert_eq!(decode::<Vec<Option<u16>>>(&bytes), Ok(nullable_ints));

    // Reject non-zero trailing padding bits in presence bitset
    assert_eq!(
        decode::<Vec<Option<u16>>>(&[1, 0b10]),
        Err(Error::Decode(DecodeFailure::InvalidFlags))
    );

    // Validated owned & borrowed decode of bit-packed and presence-bitset lists
    let bool_validation = Validation::Items {
        min: 0,
        max: 5,
        item: &Validation::Any,
    };
    let bool_bytes = encode(&vec![true, false, true]);
    let mut r = BinaryReader::new(&bool_bytes).with_validation(true);

    assert_eq!(
        <Vec<bool> as ValidatedDecode<Binary>>::decode_with_validation(&mut r, &bool_validation),
        Ok(vec![true, false, true])
    );

    let mut rb = BinaryReader::new(&bool_bytes).with_validation(true);

    assert_eq!(
        <Vec<bool> as BorrowDecode<Binary>>::decode_ref_with_validation(&mut rb, &bool_validation),
        Ok(vec![true, false, true])
    );

    let nb_bytes = encode(&nullable_bools);
    let mut r = BinaryReader::new(&nb_bytes).with_validation(true);

    assert_eq!(
        <Vec<Option<bool>> as ValidatedDecode<Binary>>::decode_with_validation(
            &mut r,
            &bool_validation
        ),
        Ok(nullable_bools.clone())
    );

    let mut rb = BinaryReader::new(&nb_bytes).with_validation(true);

    assert_eq!(
        <Vec<Option<bool>> as BorrowDecode<Binary>>::decode_ref_with_validation(
            &mut rb,
            &bool_validation
        ),
        Ok(nullable_bools)
    );

    let opt_int_validation = Validation::Items {
        min: 0,
        max: 10,
        item: &Validation::Integer { min: 0, max: 100 },
    };
    let opt_int_bytes = encode(&vec![Some(10_u16), None, Some(200_u16)]);
    let mut r = BinaryReader::new(&opt_int_bytes).with_validation(true);
    let err = <Vec<Option<u16>> as ValidatedDecode<Binary>>::decode_with_validation(
        &mut r,
        &opt_int_validation,
    )
    .unwrap_err();

    assert!(matches!(err, Error::Invalid(e) if e.path == [2]));
}

#[test]
fn should_validate_canonical_flag_pairs() {
    // Pair at bit 0 (outer) and bit 1 (inner): allowed mask = 0b11, pair mask = 0b01.
    for (byte, expected) in [
        (0b00, Ok(0b00)),
        (0b01, Ok(0b01)),
        (0b11, Ok(0b11)),
        (0b10, Err(Error::Decode(DecodeFailure::InvalidFlags))),
        (0b100, Err(Error::Decode(DecodeFailure::InvalidFlags))),
    ] {
        let buf = [byte];
        let mut reader = BinaryReader::new(&buf);

        assert_eq!(reader.read_flags_checked(0b11, 0b01), expected);
    }
}
