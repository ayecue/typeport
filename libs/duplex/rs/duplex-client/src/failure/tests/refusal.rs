#[path = "support/refusal.rs"]
mod support;

use duplex_core::{CORE, ErrorCode, Protocol, Version};

use self::support::LoginProtocol;
use crate::{VersionConflict, VersionRefusal, VersionSubject};

#[test]
fn should_return_none_for_non_version_refusal_reasons() {
    for reason in [
        ErrorCode::Denial,
        ErrorCode::Busy,
        ErrorCode::ClosedChannel,
        ErrorCode::MalformedMessage,
        ErrorCode::Insecure,
    ] {
        assert!(
            VersionRefusal::from_refusal(
                reason,
                CORE,
                LoginProtocol::VERSION,
                &[],
                LoginProtocol::VERSION,
            )
            .is_none()
        );
    }
}

#[test]
fn should_classify_protocol_version_conflicts_for_major_and_minor_cases() {
    let client = Version { major: 2, minor: 3 };

    let older = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        CORE,
        Version { major: 1, minor: 9 },
        &[],
        client,
    )
    .expect("version mismatch produces refusal");

    assert_eq!(older.subject, VersionSubject::Protocol);
    assert_eq!(older.conflict, VersionConflict::OlderProvider);
    assert_eq!(older.provider, Version { major: 1, minor: 9 });
    assert_eq!(older.client, client);

    let accepted_by_list = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        CORE,
        Version { major: 3, minor: 0 },
        &[2, 3],
        client,
    )
    .expect("accepted major list produces refusal");

    assert_eq!(
        accepted_by_list.conflict,
        VersionConflict::DefinitionDifference
    );
    assert_eq!(accepted_by_list.provider_majors, vec![2, 3]);

    let same_major = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        CORE,
        Version { major: 2, minor: 0 },
        &[],
        client,
    )
    .expect("same major different definition produces refusal");

    assert_eq!(same_major.conflict, VersionConflict::DefinitionDifference);

    let newer = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        CORE,
        Version { major: 4, minor: 0 },
        &[3],
        client,
    )
    .expect("newer major outside majors list produces refusal");

    assert_eq!(newer.conflict, VersionConflict::NewerProvider);

    let newer_compatible = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        CORE,
        Version { major: 4, minor: 0 },
        &[2],
        client,
    )
    .expect("newer major with client major accepted produces refusal");

    assert_eq!(
        newer_compatible.conflict,
        VersionConflict::DefinitionDifference
    );
}

#[test]
fn should_classify_core_version_mismatch_with_core_subject_and_client_core() {
    let provider_core = Version {
        major: CORE.major.saturating_sub(1),
        minor: 7,
    };
    let refusal = VersionRefusal::from_refusal(
        ErrorCode::VersionMismatch,
        provider_core,
        Version {
            major: 99,
            minor: 99,
        },
        &[],
        Version { major: 9, minor: 9 },
    )
    .expect("different core major produces refusal");

    assert_eq!(refusal.subject, VersionSubject::Core);
    assert_eq!(refusal.provider, provider_core);
    assert_eq!(refusal.client, CORE);

    if provider_core.major < CORE.major {
        assert_eq!(refusal.conflict, VersionConflict::OlderProvider);
    } else {
        assert_eq!(refusal.conflict, VersionConflict::NewerProvider);
    }
}

#[test]
fn should_classify_unsupported_version_reason_as_newer_provider() {
    let refusal = VersionRefusal::from_refusal(
        ErrorCode::UnsupportedVersion,
        CORE,
        Version { major: 0, minor: 1 },
        &[],
        Version { major: 1, minor: 0 },
    )
    .expect("unsupported version produces refusal");

    assert_eq!(refusal.conflict, VersionConflict::NewerProvider);
    assert_eq!(refusal.subject, VersionSubject::Protocol);
}
