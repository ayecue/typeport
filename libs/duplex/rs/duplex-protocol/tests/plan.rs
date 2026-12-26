use std::collections::BTreeMap;

use duplex_protocol::{MigrationPlan, MigrationPlanError, Plan, Role};
use typecast_binary_layout::{Bit, FieldValue, Presence};
use typedef_schema::{
    EntryKind, NumberKind, Range, Rename, StringEncoding, StringRequirements, TypeShape, Version,
    VersionMigration,
};

use crate::support::definition::SHOP;
use crate::support::plan::OLDER_SOURCE;
use crate::support::versions::VersionFixture;

#[test]
fn should_lay_out_booleans_and_presences_in_the_flags() {
    let versions =
        VersionFixture::build_history(&[(1, 0, SHOP)]).expect("the shop version is accepted");

    let plan = VersionFixture::build_plan(&versions);

    let order = &plan
        .protocol
        .as_ref()
        .expect("the shop plan has a protocol")
        .messages[0]
        .body;
    let fields: Vec<_> = order
        .fields()
        .map(|field| (field.presence, field.value.clone()))
        .collect();

    assert_eq!(
        fields,
        [
            (
                Presence::default(),
                FieldValue::Value(TypeShape::String(
                    StringEncoding::Utf8,
                    &StringRequirements::default()
                ))
            ),
            (
                Presence::default(),
                FieldValue::Value(TypeShape::Number(NumberKind::U32, &Range::default()))
            ),
            (
                Presence {
                    present: Some(Bit { unit: 0, mask: 1 }),
                    non_null: None
                },
                FieldValue::Flag(Bit { unit: 0, mask: 2 })
            ),
            (
                Presence {
                    present: None,
                    non_null: Some(Bit { unit: 0, mask: 4 })
                },
                FieldValue::Value(TypeShape::String(
                    StringEncoding::Utf8,
                    &StringRequirements::default()
                ))
            ),
        ]
    );
    assert_eq!(order.blocks[0].flags, [0b111]);
}

#[test]
fn should_plan_the_messages_a_role_handles() {
    let versions =
        VersionFixture::build_history(&[(1, 0, SHOP)]).expect("the shop version is accepted");
    let plan = VersionFixture::build_plan(&versions)
        .protocol
        .expect("the shop plan has a protocol");

    let inbound_by_role = [Role::Client, Role::Provider].map(|role| {
        let plan = plan.select_role(role);

        (
            plan.local_peer().name.clone(),
            plan.collect_inbound_messages()
                .map(|message| message.message.name.clone())
                .collect::<Vec<_>>(),
        )
    });

    assert_eq!(
        inbound_by_role,
        [
            ("Customer".to_owned(), vec!["Confirm".to_owned()]),
            (
                "Counter".to_owned(),
                vec!["Order".to_owned(), "Cancel".to_owned()]
            ),
        ]
    );
}

#[test]
fn should_plan_no_protocol_for_a_definition_of_types() {
    let versions = VersionFixture::build_history(&[(1, 0, "struct S {}")])
        .expect("the test version is accepted");

    let plan = VersionFixture::build_plan(&versions);

    assert!(plan.protocol.is_none());
}

#[test]
fn should_pair_a_message_by_its_rename() {
    let mut versions = VersionFixture::build_history(&[
        (1, 0, OLDER_SOURCE),
        (
            2,
            0,
            "use core 1.0; protocol P = \"p\" { open Login; client C {} provider D { message Total { a: u8 } -> u8 } } struct Login { user: string }",
        ),
    ])
    .expect("the test versions are accepted");
    let rules = VersionMigration {
        renames: vec![Rename {
            kind: EntryKind(21),
            path: "provider.Total".to_owned(),
            previous_name: "Sum".to_owned(),
        }],
        ..VersionMigration::default()
    };

    versions
        .apply_migrations(&BTreeMap::from([(Version::new(2, 0), rules)]))
        .expect("the rename applies");

    let (older_plan, newer_plan) = (
        Plan::new(versions.find_major(1).expect("the versions have major 1")),
        Plan::new(versions.find_major(2).expect("the versions have major 2")),
    );
    let newer_migration = versions
        .find_major(2)
        .expect("the versions have major 2")
        .migration();

    let migration = MigrationPlan::new(&older_plan, &newer_plan, newer_migration)
        .expect("the matching handshakes allow a migration plan");

    let paired_names: Vec<_> = migration
        .messages
        .iter()
        .map(|message| {
            (
                message.older_message.message.name.as_str(),
                message.newer_message.message.name.as_str(),
            )
        })
        .collect();

    assert_eq!(paired_names, [("Sum", "Total")]);
    assert!(migration.messages[0].message.automatic);
}

#[test]
fn should_refuse_to_migrate_between_majors_whose_handshakes_differ() {
    let versions = VersionFixture::build_history(&[
        (1, 0, OLDER_SOURCE),
        (
            2,
            0,
            "use core 1.0; protocol P = \"p\" { open Login; client C {} provider D { message Sum { a: u8 } -> u8 } } struct Login { user: string, token?: string }",
        ),
    ])
    .expect("the test versions are accepted");
    let (older_plan, newer_plan) = (
        Plan::new(versions.find_major(1).expect("the versions have major 1")),
        Plan::new(versions.find_major(2).expect("the versions have major 2")),
    );
    let newer_migration = versions
        .find_major(2)
        .expect("the versions have major 2")
        .migration();

    let migration = MigrationPlan::new(&older_plan, &newer_plan, newer_migration);

    assert_eq!(
        migration.err(),
        Some(MigrationPlanError::HandshakeMismatch("open"))
    );
}
