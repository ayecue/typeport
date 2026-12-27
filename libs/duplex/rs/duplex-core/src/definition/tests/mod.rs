use std::collections::HashSet;

use typedef_core::{Requirement as SourceRequirement, ValidationError};

use crate::{ErrorCode, Requirement, Role, Violation};

#[test]
fn should_convert_validation_errors_preserving_paths_and_requirements() {
    let cases = [
        (SourceRequirement::MinLength, Requirement::MinLength),
        (SourceRequirement::MaxLength, Requirement::MaxLength),
        (SourceRequirement::Minimum, Requirement::Minimum),
        (SourceRequirement::Maximum, Requirement::Maximum),
        (SourceRequirement::Pattern, Requirement::Pattern),
    ];

    for (source, expected) in cases {
        let violation = Violation::from(ValidationError {
            path: vec![0, 3, 2],
            requirement: source,
        });

        assert_eq!(violation.path, vec![0, 3, 2]);
        assert_eq!(violation.requirement, expected);
    }

    let root = Violation::from(ValidationError::new(SourceRequirement::Minimum));

    assert_eq!(root.path, Vec::<u32>::new());
}

#[test]
fn should_map_error_codes_and_roles_to_distinct_wire_values() {
    let codes = [
        ErrorCode::ClosedChannel,
        ErrorCode::Timeout,
        ErrorCode::VersionMismatch,
        ErrorCode::Busy,
        ErrorCode::ConnectionLoss,
        ErrorCode::Panic,
        ErrorCode::UnhandledMessage,
        ErrorCode::DroppedMessage,
        ErrorCode::HandlerFailure,
        ErrorCode::MalformedMessage,
        ErrorCode::UnsupportedVersion,
        ErrorCode::Denial,
        ErrorCode::Cancellation,
        ErrorCode::Insecure,
        ErrorCode::Overload,
        ErrorCode::Invalid,
    ];
    let messages: HashSet<&str> = codes.iter().map(|code| code.message()).collect();

    assert_eq!(messages.len(), codes.len());
    assert!(codes.iter().all(|code| !code.message().is_empty()));
    for code in codes {
        assert_eq!(ErrorCode::try_from(u32::from(code)), Ok(code));
        assert_eq!(code.to_string(), code.message());
    }

    assert!(ErrorCode::try_from(0).is_err());
    assert!(ErrorCode::try_from(17).is_err());

    assert_eq!(Role::Client.opposite(), Role::Provider);
    assert_eq!(Role::Provider.opposite(), Role::Client);
    for role in [Role::Client, Role::Provider] {
        assert_eq!(role.opposite().opposite(), role);
        assert_eq!(Role::try_from(u32::from(role)), Ok(role));
    }

    assert!(Role::try_from(u32::MAX).is_err());
}
