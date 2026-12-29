use std::collections::BTreeMap;

use duplex_protocol::{MessageSegment, MigrationPlan, Plan, Role};
use typecast_binary_layout::{Bit, FieldValue, Presence};
use typedef_schema::{
    Direction, EntryKind, NumberKind, Range, Rename, Rule, RuleSet, StringEncoding,
    StringRequirements, TypeShape, Version, VersionMigration,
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
                Presence::Optional(Bit { unit: 0, mask: 1 }),
                FieldValue::Flag(Bit { unit: 0, mask: 2 })
            ),
            (
                Presence::Nullable(Bit { unit: 0, mask: 4 }),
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
fn should_plan_handshake_migrations_when_handshakes_differ() {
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

    let migration = MigrationPlan::new(&older_plan, &newer_plan, newer_migration)
        .expect("evolving handshake open payload plans a migration");

    assert_eq!(migration.handshake.open.direction, Direction::Up);
    assert!(migration.handshake.open.automatic);
    assert!(!migration.handshake.open.wire_identical);
    assert!(migration.handshake.open.requires_migration());
    assert!(migration.handshake.ack.wire_identical);
    assert!(migration.handshake.refusal.wire_identical);
    assert!(migration.messages[0].message_wire_identical);
    assert!(migration.messages[0].is_segment_wire_identical(MessageSegment::ResponseEnd));

    let conversions = migration.resolve_conversions();

    assert!(conversions.iter().any(|c| c.newer().name == "Login"));
}

#[test]
fn should_support_manual_mode_and_field_level_manual_rules_on_messages() {
    let versions = VersionFixture::build_history(&[
        (1, 0, OLDER_SOURCE),
        (
            2,
            0,
            "use core 1.0; protocol P = \"p\" { open Login; client C {} provider D { message Sum { a: u8, tag: string } -> u8 } } struct Login { user: string }",
        ),
    ])
    .expect("the test versions are accepted");
    let (older_plan, newer_plan) = (
        Plan::new(versions.find_major(1).expect("the versions have major 1")),
        Plan::new(versions.find_major(2).expect("the versions have major 2")),
    );
    let rules = VersionMigration {
        up: RuleSet {
            rules: vec![Rule::Manual {
                path: "provider.Sum.tag".to_owned(),
            }],
            ..RuleSet::default()
        },
        ..VersionMigration::default()
    };

    let migration = MigrationPlan::new(&older_plan, &newer_plan, &rules)
        .expect("field-level manual rule plans cleanly");

    assert!(migration.messages[0].message.automatic);
    assert!(!migration.messages[0].message_wire_identical);

    let manual = MigrationPlan::new_manual(&older_plan, &newer_plan, &rules)
        .expect("manual mode plans cleanly");

    assert!(manual.manual);
    assert!(!manual.messages[0].message.automatic);
    assert!(!manual.messages[0].message_wire_identical);
}
