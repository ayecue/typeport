use duplex_core::ErrorCode;
use duplex_transport::frame::Rejection;
use duplex_transport::{EncodeFailure, Error};

use super::MigrationFailure;

#[test]
fn should_reject_an_unsupported_conversion_as_unavailable() {
    let error = MigrationFailure::map_code(ErrorCode::UnsupportedVersion);

    assert_eq!(error, Error::Unavailable);
    assert_eq!(
        Rejection::from_error(&error).code(),
        ErrorCode::UnsupportedVersion
    );
}

#[test]
fn should_keep_the_code_of_a_failed_conversion_local() {
    let error = MigrationFailure::map_code(ErrorCode::HandlerFailure);

    assert_eq!(
        error,
        Error::Encode(EncodeFailure::Code(ErrorCode::HandlerFailure))
    );
    assert_eq!(
        Rejection::from_error(&error).code(),
        ErrorCode::MalformedMessage
    );
}
