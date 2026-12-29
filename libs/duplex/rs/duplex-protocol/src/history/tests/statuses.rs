use typedef_schema::{HistoryFileError, Version};

use crate::Status;

#[test]
fn should_roundtrip_status_footer_extensions_at_u16_and_unicode_boundaries() {
    let statuses = vec![
        (Version::new(1, 0), Status::Current),
        (Version::new(2, 3), Status::Unavailable),
        (
            Version::new(u16::MAX, u16::MAX),
            Status::Deprecation(format!("{} 升级", "x".repeat(300))),
        ),
    ];
    let encoded = Status::encode_footer_extension(&statuses);

    assert_eq!(Status::decode_footer_extension(&encoded).unwrap(), statuses);
    assert_eq!(Status::encode_footer_extension(&[]), [0]);
    assert_eq!(Status::decode_footer_extension(&[]).unwrap(), Vec::new());
    assert_eq!(Status::decode_footer_extension(&[0]).unwrap(), Vec::new());
}

#[test]
fn should_reject_malformed_footer_extensions_with_exact_errors_and_unknown_tags() {
    for (bytes, expected) in [
        (&[0x80][..], "truncated varuint"),
        (&[1, 0x80], "truncated varuint"),
        (
            &[
                1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            ],
            "varuint exceeds ten bytes",
        ),
        (&[1, 0x80, 0x80, 0x04, 0, 0], "major exceeds u16"),
        (&[1, 1, 0x80, 0x80, 0x04, 0], "minor exceeds u16"),
        (&[1, 1, 0, 3], "unknown status"),
        (&[1, 1, 0, 2, 5, b'a'], "truncated text"),
        (&[1, 1, 0, 2, 2, 0xff, 0xfe], "status text is not UTF-8"),
        (&[0, 0], "bytes follow statuses"),
        (&[1, 1, 0, 2, 1, b'a', 0], "bytes follow statuses"),
    ] {
        let error = Status::decode_footer_extension(bytes).unwrap_err();
        let HistoryFileError::Entry { path, reason } = error else {
            panic!("unexpected error for {bytes:?}: {error}");
        };

        assert_eq!(path, "footer");
        assert_eq!(reason, expected, "{bytes:?}");
    }
}
