use std::panic;

use crate::TempFolder;
use crate::binary::{BinaryCodec, Hex};

#[test]
fn should_format_and_parse_hex_at_boundaries_and_reject_invalid_text() {
    assert_eq!(Hex::format(&[]), "");
    assert_eq!(Hex::format(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
    assert_eq!(Hex::parse(""), Vec::<u8>::new());
    assert_eq!(Hex::parse("AB"), vec![0xab]);
    assert_eq!(Hex::parse("000fa5ff"), vec![0x00, 0x0f, 0xa5, 0xff]);

    for value in [0_u8, 1, 15, 16, 127, 128, 254, 255] {
        let encoded = Hex::format(&[value]);

        assert_eq!(encoded.len(), 2);
        assert_eq!(Hex::parse(&encoded), vec![value]);
    }

    assert!(panic::catch_unwind(|| Hex::parse("f")).is_err());
    assert!(panic::catch_unwind(|| Hex::parse("zz")).is_err());
}

#[test]
fn should_decode_binary_values_only_without_trailing_or_missing_bytes() {
    let value = 0x0102_0304_u32;
    let encoded = BinaryCodec::encode_bytes(&value);

    assert_eq!(BinaryCodec::decode::<u32>(&encoded), Ok(value));
    assert_eq!(
        BinaryCodec::decode::<u32>(&BinaryCodec::encode_bytes_at_minor(&value, 0)),
        Ok(value)
    );

    let mut with_trailing = encoded.clone();

    with_trailing.push(0);
    assert!(BinaryCodec::decode::<u32>(&with_trailing).is_err());
    assert!(BinaryCodec::decode::<u32>(&encoded[..encoded.len() - 1]).is_err());
    assert!(BinaryCodec::decode::<u32>(&[]).is_err());
}

#[test]
fn should_create_nested_temp_files_uniquely_and_remove_them_on_drop() {
    let first = TempFolder::new(
        "duplex-ts-test",
        [
            ("nested/inner/a.bin", &[0_u8, 255][..]),
            ("plain.txt", b"hello"),
        ],
    );
    let second = TempFolder::new("duplex-ts-test", Vec::<(&str, &[u8])>::new());

    assert_ne!(first.path(), second.path());
    assert!(first.path().is_dir());
    assert!(first.path().starts_with(std::env::temp_dir()));
    assert_eq!(
        std::fs::read(first.path().join("nested/inner/a.bin")).expect("binary file reads"),
        vec![0, 255]
    );
    assert_eq!(
        std::fs::read(first.path().join("plain.txt")).expect("text file reads"),
        b"hello"
    );

    let path = first.path().to_path_buf();

    assert!(path.exists());
    drop(first);
    assert!(!path.exists());
}
