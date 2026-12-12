use typecast_termbase::{DecodeFailure, Error, TermbaseReader, TermbaseWriter};

use crate::support::values::{create_text, decode, encode, find_failure};

#[test]
fn should_write_integers_as_decimal_numbers() {
    assert_eq!(encode(&vec![0_u32, 16_384]), "2,0,16384|");
    assert_eq!(encode(&vec![i64::MIN]), "1,-9223372036854775808|");
    assert_eq!(
        decode::<Vec<u64>>("1,18446744073709551615|"),
        Ok(vec![u64::MAX])
    );
    assert_eq!(encode(&vec![true, false]), "2,1,0|");
}

#[test]
fn should_write_a_presence_flag_before_a_nullable_value() {
    let values = vec![Some(7_u32), None, Some(0)];

    assert_eq!(encode(&values), "3,1,7,0,1,0|");
    assert_eq!(decode::<Vec<Option<u32>>>("3,1,7,0,1,0|"), Ok(values));
    assert_eq!(
        decode::<Option<String>>("1,2|hi"),
        Ok(Some("hi".to_owned()))
    );
    assert_eq!(
        find_failure::<Vec<Option<u32>>>("1,2|"),
        "[0] is 2, outside 0 to 1"
    );
}

#[test]
fn should_reject_integers_outside_their_type() {
    assert_eq!(
        find_failure::<Vec<u8>>("1,256|"),
        "[0] is 256, outside 0 to 255"
    );
    assert_eq!(
        find_failure::<Vec<bool>>("1,2|"),
        "[0] is 2, outside 0 to 1"
    );
    assert_eq!(
        find_failure::<Vec<i8>>("1,-129|"),
        "[0] is -129, outside -128 to 127"
    );
}

#[test]
fn should_preserve_string_text_after_its_utf16_length() {
    let text = "a;b,|\u{1f600}";

    assert_eq!(encode(text), format!("7|{text}"));
    assert_eq!(decode::<String>(&encode(text)), Ok(text.to_owned()));
    assert_eq!(
        find_failure::<String>("1|\u{1f600}"),
        "the next value is 1 characters long, which splits a character"
    );
}

#[test]
fn should_write_unit_lists_as_their_unit_count_and_units() {
    let mut writer = TermbaseWriter::new();

    writer
        .write_units(&[3_u16, 255, 16_383, 16_384])
        .expect("short");

    assert_eq!(writer.values(), "5");
    assert_eq!(writer.buffer(), create_text(&[3, 255, 16_383, 0x4000, 1]));

    let mut reader = TermbaseReader::new(writer.values(), writer.buffer());

    assert_eq!(reader.read_units::<u32>(), Ok(vec![3, 255, 16_383, 16_384]));
    assert_eq!(reader.verify_end(), Ok(()));
}

#[test]
fn should_pack_bytes_15_bits_per_unit_low_bits_first() {
    let bytes: Vec<u8> = (0..=255).collect();

    for count in [0, 1, 2, 15, 16, 256] {
        let mut writer = TermbaseWriter::new();

        writer.write_packed_bytes(&bytes[..count]);

        let mut reader = TermbaseReader::new("", writer.buffer());

        assert_eq!(
            writer.buffer().chars().count(),
            (count * 8).div_ceil(15),
            "{count}"
        );
        assert_eq!(reader.read_packed_bytes(count), Ok(bytes[..count].to_vec()));
        assert_eq!(reader.verify_end(), Ok(()));
    }

    let mut writer = TermbaseWriter::new();

    writer.write_packed_bytes(&[0xff, 0x01]);

    assert_eq!(writer.buffer(), create_text(&[0x1ff, 0]));
    assert_eq!(
        TermbaseReader::new("", &create_text(&[1])).read_packed_bytes(2),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );
}

#[test]
fn should_reject_a_value_text_without_a_separator() {
    assert_eq!(
        decode::<u32>("7"),
        Err(Error::Decode(DecodeFailure::InputEnd))
    );
}
