use duplex_core::ErrorCode;
use duplex_provider::MigrationFailure;
use typecast_binary::{EncodeFailure, Error};

#[test]
fn should_distinguish_unavailable_values_from_malformed_output() {
    assert_eq!(
        MigrationFailure::from_codec(Error::Encode(EncodeFailure::Unavailable)),
        ErrorCode::UnsupportedVersion
    );
    assert_eq!(
        MigrationFailure::from_codec(Error::Encode(EncodeFailure::LengthOverflow)),
        ErrorCode::MalformedMessage
    );
}
