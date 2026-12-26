use duplex_core::definition::{self, ErrorCode, Violation};
use duplex_transport::frame::Rejection;
use duplex_transport::{DecodeFailure, EncodeFailure, Error};
use typecast_binary::{DecodeFailure as BinaryDecodeFailure, EncodeFailure as BinaryEncodeFailure};
use typedef_core::{Requirement, ValidationError};

use super::ErrorMapper;

#[test]
fn should_preserve_every_requirement_and_its_path() {
    let requirements = [
        (Requirement::MinLength, definition::Requirement::MinLength),
        (Requirement::MaxLength, definition::Requirement::MaxLength),
        (Requirement::Minimum, definition::Requirement::Minimum),
        (Requirement::Maximum, definition::Requirement::Maximum),
        (Requirement::Pattern, definition::Requirement::Pattern),
    ];

    for (source, requirement) in requirements {
        let error = ValidationError {
            path: vec![2, 1],
            requirement: source,
        };
        let mapped = Error::Invalid(Violation {
            path: vec![2, 1],
            requirement,
        });

        assert_eq!(ErrorMapper::map_validation(error.clone()), mapped);
        assert_eq!(
            Error::from(typecast_binary::Error::Invalid(error.clone())),
            mapped
        );
        assert_eq!(
            ErrorMapper::map_codec(typecast_binary::Error::Invalid(error)),
            mapped
        );
    }
}

#[test]
fn should_preserve_codec_failure_kinds_and_rejection_codes() {
    let overflow = BinaryEncodeFailure::LengthOverflow;
    let boolean = BinaryDecodeFailure::InvalidBoolean;
    let failures = [
        (
            typecast_binary::Error::Encode(BinaryEncodeFailure::Unavailable),
            Error::Unavailable,
            ErrorCode::UnsupportedVersion,
        ),
        (
            typecast_binary::Error::Encode(overflow.clone()),
            Error::Encode(EncodeFailure::Value(overflow.to_string())),
            ErrorCode::MalformedMessage,
        ),
        (
            typecast_binary::Error::Decode(boolean.clone()),
            Error::Decode(DecodeFailure::Value(boolean.to_string())),
            ErrorCode::MalformedMessage,
        ),
    ];

    for (source, error, code) in failures {
        let mapped = ErrorMapper::map_codec(source);

        assert_eq!(mapped, error);
        assert_eq!(Rejection::from_error(&mapped).code(), code);
    }
}
