use duplex_core::ErrorCode;
use duplex_test_support::fixtures::inventory_provider_migration::InventoryMigration1;
use duplex_test_support::fixtures::{inventory_provider as v1, inventory_v2_provider as v2};

use crate::support::migration::InventoryMigration;

#[test]
fn should_move_plain_fields_into_a_flattened_struct() {
    let message = v1::Store {
        shelf: "a1".into(),
        labels: vec!["red".to_owned(), "blue".to_owned()].into(),
        sizes: vec![1, u32::MAX].into(),
    };

    assert_eq!(
        InventoryMigration.migrate_store(message),
        Ok(v2::Store {
            place: v2::Place {
                shelf: "a1".to_owned(),
                labels: vec!["red".to_owned(), "blue".to_owned()],
                sizes: vec![1, u64::from(u32::MAX)],
            },
        })
    );
}

#[test]
fn should_move_fields_between_flattened_structs() {
    let message = v1::Move {
        place: v1::Place {
            shelf: "a1".to_owned(),
            labels: vec!["red".to_owned()],
            sizes: vec![7],
        },
        reason: "full".into(),
    };

    assert_eq!(
        InventoryMigration.migrate_move(message),
        Ok(v2::Move {
            shelf: "a1".into(),
            labels: vec!["red".to_owned()].into(),
            sizes: vec![7].into(),
            detail: v2::Detail {
                reason: "full".to_owned(),
            },
        })
    );
}

#[test]
fn should_apply_defaults_to_added_and_flattened_fields() {
    assert_eq!(
        InventoryMigration.migrate_count(v1::Count { id: 3 }),
        Ok(v2::Count {
            id: 3,
            title: "all".into(),
            note: None,
            filter: v2::Filter {
                owners: vec!["any".to_owned()],
                tag: None,
            },
        })
    );
}

#[test]
fn should_downgrade_a_flattened_struct_and_reject_an_overflow() {
    let create_report = |size| v2::Report {
        shelf: "a1".into(),
        labels: vec!["red".to_owned()].into(),
        sizes: vec![size].into(),
        id: 3,
    };

    assert_eq!(
        InventoryMigration.migrate_report(create_report(7)),
        Ok(v1::Report {
            place: v1::Place {
                shelf: "a1".to_owned(),
                labels: vec!["red".to_owned()],
                sizes: vec![7],
            },
            id: 3,
        })
    );
    assert_eq!(
        InventoryMigration.migrate_report(create_report(u64::MAX)),
        Err(ErrorCode::UnsupportedVersion)
    );
}

#[test]
fn should_call_the_manual_method_of_a_flattened_struct() {
    let message = v1::Ship {
        shipment: v1::Shipment {
            shelf: "a1".to_owned(),
            id: 3,
            weights: Some(vec![1, 2]),
            prices: Some(vec![Some(5), None]),
            is_fragile: true,
        },
        change: v1::Change::Moved {
            shelf: "b2".to_owned(),
            id: 4,
        },
    };

    assert_eq!(
        InventoryMigration.migrate_ship(message),
        Ok(v2::Ship {
            shipment: v2::Shipment {
                origin: v2::Origin {
                    shelf: "shipped a1".to_owned(),
                    region: "region 3".to_owned(),
                },
                id: 3,
                weights: Some(vec![1, 2]),
                prices: Some(vec![Some(5), None]),
                is_fragile: true,
                handling: "careful".to_owned(),
            },
            change: v2::Change::Moved {
                origin: v2::Origin {
                    shelf: "moved b2".to_owned(),
                    region: "region 4".to_owned(),
                },
                id: 4,
            },
        })
    );
}

#[test]
fn should_preserve_absent_optional_lists() {
    let create_shipment = |weights, prices| v1::Ship {
        shipment: v1::Shipment {
            shelf: "a1".to_owned(),
            id: 3,
            weights,
            prices,
            is_fragile: false,
        },
        change: v1::Change::Removed,
    };
    let migrate = |message| {
        let shipment = InventoryMigration.migrate_ship(message)?.shipment;

        Ok::<_, ErrorCode>((shipment.weights, shipment.prices))
    };

    assert_eq!(
        migrate(create_shipment(Some(vec![1]), None)),
        Ok((Some(vec![1]), None))
    );
    assert_eq!(
        migrate(create_shipment(None, Some(vec![Some(5)]))),
        Ok((None, Some(vec![Some(5)])))
    );
}

#[test]
fn should_map_both_bool_values() {
    for (is_fragile, handling) in [(true, "careful"), (false, "normal")] {
        let message = v1::Ship {
            shipment: v1::Shipment {
                shelf: "a1".to_owned(),
                id: 3,
                weights: None,
                prices: None,
                is_fragile,
            },
            change: v1::Change::Removed,
        };
        let shipment = InventoryMigration
            .migrate_ship(message)
            .expect("the message migrates")
            .shipment;

        assert_eq!(shipment.is_fragile, is_fragile);
        assert_eq!(shipment.handling, handling);
    }
}

#[test]
fn should_call_the_manual_method_of_a_flattened_struct_on_downgrade() {
    let message = v2::Return {
        parcel: v2::Parcel {
            shelf: "a1".to_owned(),
            id: 3,
        },
    };

    assert_eq!(
        InventoryMigration.migrate_return(message),
        Ok(v1::Return {
            parcel: v1::Parcel {
                place: v1::Place {
                    shelf: "returned a1".to_owned(),
                    labels: vec!["parcel".to_owned()],
                    sizes: vec![3],
                },
                id: 3,
            },
        })
    );
}
