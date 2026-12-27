#[path = "support/mod.rs"]
mod support;

use std::rc::Rc;

use duplex_channel::endpoint::Payload;
use duplex_core::{CORE, ErrorCode, Protocol, Version, VersionTable};
use duplex_test_support::fixtures::calculator_v2_provider as v2;
use typecast_binary::Binary;

use self::support::{CUSTOM_VERSIONS, SampleProtocol, V2Protocol};
use super::{HandshakeCodec, Negotiation, ProviderCodec};
use crate::migration::{CodecMigration, MigrationTable};

#[test]
fn should_negotiate_native_minor_and_emit_deprecation_note_only_for_deprecated_minor() {
    let table = || VersionTable {
        version: Version { major: 1, minor: 3 },
        versions: CUSTOM_VERSIONS,
    };
    let migrations = MigrationTable::default();

    let current = Negotiation::resolve(
        &migrations,
        table(),
        CORE,
        Version { major: 1, minor: 0 },
        101,
    )
    .expect("current minor resolves");
    let current_ack = current.prepare(Vec::new(), [3_u8; 16]);

    assert_eq!(current_ack.control.protocol, Version { major: 1, minor: 0 });
    assert_eq!(current_ack.control.fingerprint, 101);
    assert_eq!(current_ack.control.deprecation, None);
    assert!(current_ack.proposal.codec.is_none());
    assert!(current_ack.proposal.deprecation.is_none());

    let deprecated = Negotiation::resolve(
        &migrations,
        table(),
        CORE,
        Version { major: 1, minor: 1 },
        102,
    )
    .expect("deprecated minor still resolves");
    let deprecated_ack = deprecated.prepare(Vec::from([1_u8, 2]), [9_u8; 16]);

    assert_eq!(
        deprecated_ack.control.deprecation.as_deref(),
        Some("use minor 3")
    );
    assert_eq!(
        deprecated_ack.proposal.deprecation,
        Some((Version { major: 1, minor: 1 }, "use minor 3".to_owned()))
    );
    assert_eq!(deprecated_ack.control.payload, vec![1, 2]);
}

#[test]
fn should_reject_wrong_core_major_wrong_fingerprint_and_unavailable_status() {
    let table = || VersionTable {
        version: Version { major: 1, minor: 3 },
        versions: CUSTOM_VERSIONS,
    };
    let migrations = MigrationTable::default();

    assert_eq!(
        Negotiation::resolve(
            &migrations,
            table(),
            Version {
                major: CORE.major + 1,
                minor: 0,
            },
            Version { major: 1, minor: 0 },
            101,
        )
        .err(),
        Some(ErrorCode::VersionMismatch)
    );

    assert_eq!(
        Negotiation::resolve(
            &migrations,
            table(),
            CORE,
            Version { major: 1, minor: 0 },
            999,
        )
        .err(),
        Some(ErrorCode::VersionMismatch)
    );

    assert_eq!(
        Negotiation::resolve(
            &migrations,
            table(),
            CORE,
            Version { major: 1, minor: 2 },
            103,
        )
        .err(),
        Some(ErrorCode::UnsupportedVersion)
    );
}

#[test]
fn should_clamp_newer_peer_protocol_minor_to_server_minor() {
    let table = VersionTable {
        version: Version { major: 1, minor: 3 },
        versions: CUSTOM_VERSIONS,
    };
    let migrations = MigrationTable::default();
    let candidate = Negotiation::resolve(
        &migrations,
        table,
        Version {
            major: CORE.major,
            minor: CORE.minor.saturating_add(5),
        },
        Version {
            major: 1,
            minor: 99,
        },
        0xdead,
    )
    .expect("higher peer minor negotiates down to server minor");

    let ack = candidate.prepare(Vec::new(), [1_u8; 16]);

    assert_eq!(ack.control.protocol, Version { major: 1, minor: 3 });
    assert_eq!(ack.control.fingerprint, 104);
}

#[test]
fn should_resolve_migrated_major_with_local_migration_step_and_refuse_unmapped() {
    use crate::migration::test_support::AddConversion;

    let mut migrations = MigrationTable::default();

    migrations.add(Rc::new(CodecMigration::<AddConversion, Binary>::new(
        AddConversion,
    )));
    assert!(migrations.validate::<v2::Calculator>().is_ok());

    let native_v2 = VersionTable {
        version: V2Protocol::VERSION,
        versions: V2Protocol::VERSIONS,
    };
    let path = migrations
        .find_path(V2Protocol::VERSION.major - 1)
        .expect("migration path from major 1 exists");
    let older_table = path.versions();
    let older_version = older_table.version;
    let older_fingerprint = older_table
        .find_fingerprint(older_version.minor)
        .expect("older version has fingerprint");

    assert_eq!(
        Negotiation::resolve(
            &MigrationTable::default(),
            native_v2,
            CORE,
            older_version,
            older_fingerprint,
        )
        .err(),
        Some(ErrorCode::VersionMismatch)
    );

    assert_eq!(
        Negotiation::resolve(
            &migrations,
            native_v2,
            CORE,
            older_version,
            older_fingerprint ^ 1,
        )
        .err(),
        Some(ErrorCode::VersionMismatch)
    );

    let migrated = Negotiation::resolve(
        &migrations,
        native_v2,
        CORE,
        older_version,
        older_fingerprint,
    )
    .expect("correct older fingerprint resolves migrated major");
    let ack = migrated.prepare(Vec::new(), [2_u8; 16]);

    assert_eq!(ack.control.protocol.major, older_version.major);
    assert!(ack.proposal.codec.is_some());
}

#[test]
fn should_decode_open_and_encode_ack_and_refusal_via_sample_protocol_codec() {
    let open_value = String::from("open-payload");
    let encoded_open = Payload::encode::<Binary, _>(&open_value, SampleProtocol::OPEN_LAYOUT)
        .expect("open payload encodes");
    let decoded_open = <SampleProtocol as ProviderCodec<Binary>>::decode_open(&encoded_open)
        .expect("open payload decodes");

    assert_eq!(decoded_open, open_value);

    assert!(<SampleProtocol as ProviderCodec<Binary>>::decode_open(&[0xff, 0xff]).is_err());

    let mut trailing = encoded_open.clone();

    trailing.push(0);
    assert!(<SampleProtocol as ProviderCodec<Binary>>::decode_open(&trailing).is_err());
    assert!(<SampleProtocol as ProviderCodec<Binary>>::decode_open(&[2, 0xff, 0xfe]).is_err());

    let ack_value = String::from("ack-payload");
    let encoded_ack =
        <SampleProtocol as ProviderCodec<Binary>>::encode_ack(&ack_value).expect("ack encodes");
    let decoded_ack: String =
        Payload::decode::<Binary, _>(&encoded_ack, SampleProtocol::ACK_LAYOUT)
            .expect("ack decodes");

    assert_eq!(decoded_ack, ack_value);

    let refusal_value = String::from("refusal-reason");
    let encoded_refusal = <SampleProtocol as ProviderCodec<Binary>>::encode_refusal(&refusal_value)
        .expect("refusal encodes");
    let decoded_refusal: String =
        Payload::decode::<Binary, _>(&encoded_refusal, SampleProtocol::REFUSAL_LAYOUT)
            .expect("refusal decodes");

    assert_eq!(decoded_refusal, refusal_value);

    let codec = HandshakeCodec::<SampleProtocol>::new::<Binary>();

    assert!((codec.decode_open)(&[0xff]).is_err());
    assert_eq!(
        (codec.decode_open)(&encoded_open).expect("fn pointer decodes"),
        open_value
    );
    assert_eq!(
        (codec.encode_ack)(&ack_value).expect("fn pointer encodes ack"),
        encoded_ack
    );
    assert_eq!(
        (codec.encode_refusal)(&refusal_value).expect("fn pointer encodes refusal"),
        encoded_refusal
    );
}
