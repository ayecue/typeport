#[path = "support/codec.rs"]
mod support;

use std::any::TypeId;
use std::rc::Rc;

use duplex_core::{ErrorCode, Message, MessageSegment, Protocol, Role};
use duplex_test_support::fixtures::{calculator_provider as v1, calculator_v2_provider as v2};
use duplex_transport::{EncodeFailure as TransportEncodeFailure, Error};
use typecast_binary::{Binary, BinaryWriter};
use typecast_core::{Decode, Encode};
use typedef_core::MigrationError;

use self::support::{BodyCodec, V1Protocol, V2Protocol};
use crate::ListenError;
use crate::migration::test_support::{AddConversion, CrossProtocolStep, StepA, StepB};
use crate::migration::{CodecMigration, MigrationFailure, MigrationStep, MigrationTable};

#[test]
fn should_expose_peer_versions_channels_and_find_older_message_mappings() {
    let migration = CodecMigration::<AddConversion, Binary>::new(AddConversion);

    assert_eq!(migration.older_peer(), TypeId::of::<v1::Calculator>());
    assert_eq!(migration.newer_peer(), TypeId::of::<v2::Calculator>());
    assert_eq!(migration.channel(), V1Protocol::CHANNEL_ID);
    assert_eq!(migration.newer_channel(), V2Protocol::CHANNEL_ID);
    assert_eq!(migration.newer_major(), 2);
    assert_eq!(migration.older_version(), V1Protocol::VERSION);
    assert_eq!(migration.versions(), V1Protocol::VERSIONS);

    for type_id in [0, 1] {
        assert_eq!(
            migration.find_older_message(Role::Provider, type_id),
            Some(type_id)
        );
        assert_eq!(
            migration.find_older_message(Role::Client, type_id),
            Some(type_id)
        );
    }

    for type_id in 2..=5 {
        assert_eq!(
            migration.find_older_message(Role::Provider, type_id),
            Some(type_id)
        );
        assert_eq!(migration.find_older_message(Role::Client, type_id), None);
    }

    assert_eq!(migration.find_older_message(Role::Provider, u32::MAX), None);
}

#[test]
fn should_migrate_add_payload_and_response_end_and_verify_end_of_input() {
    let migration = CodecMigration::<AddConversion, Binary>::new(AddConversion);
    let type_id = <v1::Add as Message>::ID;
    let body = BodyCodec::encode_add(&v1::Add { a: -3, b: 10 });

    let (new_type_id, migrated) = migration
        .migrate(
            MessageSegment::Message,
            Role::Provider,
            type_id,
            &body,
            0,
            0,
        )
        .expect("Add migrates");

    assert_eq!(new_type_id, type_id);

    let mut reader = typecast_binary::BinaryReader::new(&migrated);
    let decoded = <v2::Add<'static> as Decode<Binary>>::decode(&mut reader)
        .expect("migrated Add decodes as v2 Add");

    assert_eq!(decoded.terms.as_ref(), &[-3, 10][..]);

    let mut extra_trailing = body.clone();

    extra_trailing.push(0);
    assert_eq!(
        migration
            .migrate(
                MessageSegment::Message,
                Role::Provider,
                type_id,
                &extra_trailing,
                0,
                0,
            )
            .err(),
        Some(ErrorCode::MalformedMessage)
    );

    assert_eq!(
        migration
            .migrate(
                MessageSegment::Message,
                Role::Provider,
                type_id,
                &[0xff],
                0,
                0,
            )
            .err(),
        Some(ErrorCode::MalformedMessage)
    );

    let mut writer = BinaryWriter::new();

    Encode::<Binary>::encode(&123_i64, &mut writer).unwrap();

    let (response_type, response_body) = migration
        .migrate(
            MessageSegment::ResponseEnd,
            Role::Provider,
            type_id,
            &writer.into_bytes(),
            0,
            0,
        )
        .expect("response end migration passes value through");

    assert_eq!(response_type, type_id);

    let decoded_value =
        <i64 as Decode<Binary>>::decode(&mut typecast_binary::BinaryReader::new(&response_body))
            .expect("response value decodes");

    assert_eq!(decoded_value, 123);

    assert_eq!(
        migration
            .migrate(MessageSegment::Message, Role::Provider, 999, &[], 0, 0)
            .err(),
        Some(ErrorCode::UnsupportedVersion)
    );
}

#[test]
fn should_validate_migration_table_happy_path_and_collect_supported_majors() {
    let mut table = MigrationTable::default();

    table.add(Rc::new(CodecMigration::<StepB, Binary>::new(StepB)));

    assert!(table.validate::<v2::Calculator>().is_ok());
    assert!(table.validate::<v2::Calculator>().is_ok());
    assert_eq!(table.collect_majors(2), vec![1, 2]);
    assert!(table.find_path(2).is_none());

    let path = table.find_path(1).expect("path from major 1 exists");

    assert_eq!(path.versions().version.major, 1);

    let mut empty = MigrationTable::default();

    assert!(empty.validate::<v2::Calculator>().is_ok());
    assert!(empty.find_path(1).is_none());
    assert_eq!(empty.collect_majors(2), vec![2]);
}

#[test]
fn should_validate_migration_table_error_branches() {
    let mut duplicate = MigrationTable::default();

    duplicate.add(Rc::new(CodecMigration::<StepA, Binary>::new(StepA)));
    duplicate.add(Rc::new(CodecMigration::<StepB, Binary>::new(StepB)));
    assert_eq!(
        duplicate.validate::<v2::Calculator>().err(),
        Some(ListenError::InvalidMigration("duplicate older major"))
    );

    let mut channel_mismatch = MigrationTable::default();

    channel_mismatch.add(Rc::new(CodecMigration::<CrossProtocolStep, Binary>::new(
        CrossProtocolStep,
    )));
    assert_eq!(
        channel_mismatch.validate::<v2::Calculator>().err(),
        Some(ListenError::InvalidMigration("channel mismatch"))
    );

    let mut non_adjacent = MigrationTable::default();

    non_adjacent.add(Rc::new(CodecMigration::<AddConversion, Binary>::new(
        AddConversion,
    )));
    assert_eq!(
        non_adjacent.validate::<v1::Calculator>().err(),
        Some(ListenError::InvalidMigration(
            "missing or non-adjacent major"
        ))
    );
}

#[test]
fn should_map_migration_errors_and_codec_failures_to_error_codes() {
    assert_eq!(MigrationFailure::convert(|| Ok(7_u32)), Ok(7));
    assert_eq!(
        MigrationFailure::convert::<()>(|| Err(MigrationError::new("cannot convert"))).err(),
        Some(ErrorCode::UnsupportedVersion)
    );

    let unavailable = typecast_binary::Error::Encode(typecast_binary::EncodeFailure::Unavailable);

    assert_eq!(
        MigrationFailure::from_codec(unavailable),
        ErrorCode::UnsupportedVersion
    );

    let malformed = typecast_binary::Error::Decode(typecast_binary::DecodeFailure::InputEnd);

    assert_eq!(
        MigrationFailure::from_codec(malformed),
        ErrorCode::MalformedMessage
    );

    assert!(matches!(
        MigrationFailure::map_code(ErrorCode::UnsupportedVersion),
        Error::Unavailable
    ));
    assert!(matches!(
        MigrationFailure::map_code(ErrorCode::Denial),
        Error::Encode(TransportEncodeFailure::Code(ErrorCode::Denial))
    ));
}
