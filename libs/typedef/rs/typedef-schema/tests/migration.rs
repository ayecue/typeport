use typedef_schema::{
    ConversionKind, ConversionMode, Direction, EntryKind, FillSource, Literal,
    MigrationResponseTable, MigrationSurvey, ResponseSection, Rule, RuleSet, Schema, SurveyError,
    TypeMigration, TypeShape, VersionMigration,
};

use crate::support::expect_error;
use crate::support::migration::{create_rename, parse_pair};

#[test]
fn should_convert_text_automatically_between_binary_encodings() {
    let older = Schema::parse("struct Text { labels: record<string, list<string>> }").unwrap();
    let newer =
        Schema::parse("struct Text { labels: record<string<utf16le>, list<string<utf16le>>> }")
            .unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    for direction in [Direction::Up, Direction::Down] {
        let conversions = migration.resolve_all_conversions(direction);

        assert_eq!(conversions.len(), 1);
        assert!(conversions[0].is_automatic());
    }
}

#[test]
fn should_pair_types_by_name_or_rename() {
    let (older, newer, rules) = parse_pair();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let counterpart = |direction, name| {
        migration
            .find_counterpart(direction, name)
            .map(|declaration| declaration.name.as_str())
    };

    assert_eq!(
        [
            counterpart(Direction::Up, "World"),
            counterpart(Direction::Down, "Daemon"),
            counterpart(Direction::Up, "Limits"),
            counterpart(Direction::Down, "World"),
        ],
        [Some("Daemon"), Some("World"), Some("Limits"), None]
    );
}

#[test]
fn should_convert_automatically_when_every_item_pairs_up() {
    let (older, newer, rules) = parse_pair();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let automatic = |direction| {
        migration
            .resolve_all_conversions(direction)
            .into_iter()
            .map(|conversion| (conversion.newer().name.as_str(), conversion.is_automatic()))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        automatic(Direction::Up),
        [
            ("Channel", true),
            ("Daemon", true),
            ("Limits", true),
            ("Sum", false)
        ]
    );
    assert_eq!(
        automatic(Direction::Down),
        [
            ("Channel", false),
            ("Daemon", true),
            ("Limits", true),
            ("Sum", false)
        ]
    );
}

#[test]
fn should_resolve_only_the_conversions_a_value_uses() {
    let (older, newer, rules) = parse_pair();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let names = migration
        .resolve_conversions(
            Direction::Up,
            [(&TypeShape::Struct("World"), &TypeShape::Struct("Daemon"))],
        )
        .into_iter()
        .map(|conversion| conversion.newer().name.as_str())
        .collect::<Vec<_>>();

    assert_eq!(names, ["Channel", "Daemon", "Limits"]);
}

#[test]
fn should_not_convert_fields_that_change_being_optional_or_lack_a_default() {
    let older = Schema::parse("struct A { b: u8, c: u8 }").unwrap();
    let newer = Schema::parse("struct A { b?: u8, c: u8, d: u8 }").unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    assert!(
        migration
            .resolve_all_conversions(Direction::Up)
            .iter()
            .all(|conversion| !conversion.is_automatic())
    );
}

#[test]
fn should_reject_a_rename_the_older_major_lacks() {
    let older = Schema::parse("struct A { b: u8 }\nenum E { X }").unwrap();
    let renames = [
        (
            "struct B { b: u8 }\nenum E { X }",
            create_rename(EntryKind::STRUCT, "B", "Missing"),
        ),
        (
            "struct A { c: u8 }\nenum E { X }",
            create_rename(EntryKind::FIELD, "A.c", "missing"),
        ),
        (
            "struct A { b: u8 }\nenum E { Y }",
            create_rename(EntryKind::MEMBER, "E.Y", "Missing"),
        ),
    ];
    let messages = renames.map(|(source, rename)| {
        let rules = VersionMigration {
            renames: vec![rename],
            ..VersionMigration::default()
        };
        let mut newer = Schema::parse(source).unwrap();

        rules.apply_renames(&mut newer).unwrap();

        expect_error(TypeMigration::new(&older, &newer, &rules).map(|_| ()))
    });

    assert_eq!(
        messages,
        [
            "1:1: the migration pairs `B` with the type `Missing`, which the previous major doesn't declare",
            "1:12: the migration pairs `c` with the field `missing`, which the previous major doesn't declare",
            "2:10: the migration pairs `Y` with the member `Missing`, which the previous major doesn't declare",
        ]
    );
}

#[test]
fn should_reject_ambiguous_renames() {
    let cases = [
        (
            "struct A {}\nstruct B {}",
            vec![
                create_rename(EntryKind::STRUCT, "A", "C"),
                create_rename(EntryKind::STRUCT, "B", "C"),
            ],
        ),
        (
            "struct A {}\nstruct B {}",
            vec![create_rename(EntryKind::STRUCT, "A", "B")],
        ),
        (
            "struct A { b: u8 }",
            vec![create_rename(EntryKind::FIELD, "A.c", "d")],
        ),
    ];
    let messages = cases.map(|(source, renames)| {
        let rules = VersionMigration {
            renames,
            ..VersionMigration::default()
        };

        rules
            .apply_renames(&mut Schema::parse(source).unwrap())
            .expect_err("the renames are invalid")
    });

    assert_eq!(
        messages,
        [
            "two items are renames of `C`; an item converts to at most one item",
            "`A` is a rename of `B`, but an item of that name still exists",
            "the renamed item `A.c` doesn't exist",
        ]
    );
}

#[test]
fn should_convert_automatically_with_fill_drop_and_map_rules() {
    let older = Schema::parse(
        "enum Level { Info, Verbose }\nstruct Task { client: string, level: Level, legacy: u8 }",
    )
    .unwrap();
    let newer = Schema::parse(
        "enum Level { Info, Debug }\nstruct Task { client: string, owner: string, level: Level }",
    )
    .unwrap();
    let rules = VersionMigration {
        up: RuleSet {
            mode: ConversionMode::Automatic,
            rules: vec![
                Rule::Fill {
                    path: "Task.owner".to_owned(),
                    source: FillSource::Copy("client".to_owned()),
                },
                Rule::Drop {
                    path: "Task.legacy".to_owned(),
                },
                Rule::Map {
                    path: "Level.Verbose".to_owned(),
                    target: "Debug".to_owned(),
                },
            ],
        },
        down: RuleSet {
            mode: ConversionMode::Unavailable,
            rules: Vec::new(),
        },
        ..VersionMigration::default()
    };
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let kinds = |direction| {
        migration
            .resolve_all_conversions(direction)
            .into_iter()
            .map(|conversion| (conversion.newer().name.as_str(), conversion.kind))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        kinds(Direction::Up),
        [
            ("Level", ConversionKind::Automatic),
            ("Task", ConversionKind::Automatic)
        ]
    );
    assert_eq!(
        kinds(Direction::Down),
        [
            ("Level", ConversionKind::Unavailable),
            ("Task", ConversionKind::Unavailable)
        ]
    );
}

#[test]
fn should_ask_for_renames_before_fills_and_the_down_conversion() {
    let older = Schema::parse("struct World { port: u16, seed: string }").unwrap();
    let newer =
        Schema::parse("struct Daemon { daemon_port: u16, seed: string, owner: string }").unwrap();
    let mut responses = MigrationResponseTable::default();
    let resolve = |responses: &MigrationResponseTable| {
        MigrationSurvey::new(&older, &newer, responses).resolve()
    };
    let query = |responses: &MigrationResponseTable| match resolve(responses) {
        Err(SurveyError::OpenQuestions(questions)) => questions
            .into_iter()
            .map(|question| (question.section, question.key))
            .collect::<Vec<_>>(),
        result => panic!("expected questions, got {result:?}"),
    };

    assert_eq!(
        query(&responses),
        [(ResponseSection::Rename, "World".to_owned())]
    );

    responses.insert(ResponseSection::Rename, "World", "Daemon");

    assert_eq!(
        query(&responses),
        [(ResponseSection::Rename, "World.port".to_owned())]
    );

    responses.insert(ResponseSection::Rename, "World.port", "daemon_port");

    assert_eq!(
        query(&responses),
        [
            (ResponseSection::Up, "Daemon.owner".to_owned()),
            (ResponseSection::Down, "conversion".to_owned())
        ]
    );

    responses.insert(ResponseSection::Up, "Daemon.owner", "constant \"root\"");
    responses.insert(ResponseSection::Down, "conversion", "allow");

    let rules = resolve(&responses).unwrap();

    assert_eq!(
        rules.renames,
        [
            create_rename(EntryKind::STRUCT, "Daemon", "World"),
            create_rename(EntryKind::FIELD, "Daemon.daemon_port", "port"),
        ]
    );
    assert_eq!(
        rules.up.rules,
        [Rule::Fill {
            path: "Daemon.owner".to_owned(),
            source: FillSource::Constant(Literal::Text("root".to_owned())),
        }]
    );
    assert_eq!(
        rules.down.rules,
        [Rule::Drop {
            path: "Daemon.owner".to_owned()
        }]
    );
}

#[test]
fn should_reject_a_fill_of_another_type() {
    let older = Schema::parse("struct A { count: u8 }").unwrap();
    let newer = Schema::parse("struct A { count: u8, name: string }").unwrap();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, "A.name", "copy count");
    responses.insert(ResponseSection::Down, "conversion", "unavailable");

    let error = MigrationSurvey::new(&older, &newer, &responses)
        .resolve()
        .expect_err("the fill is invalid");

    assert!(
        error
            .to_string()
            .ends_with("`copy count` doesn't give `name` a value of its type from `A`"),
        "{error}"
    );
}

#[test]
fn should_compare_handshake_types_exactly() {
    let (older, newer, rules) = parse_pair();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    assert!(migration.is_identical(&TypeShape::Struct("Limits"), &TypeShape::Struct("Limits")));
    assert!(!migration.is_identical(
        &TypeShape::Enumeration("Channel"),
        &TypeShape::Enumeration("Channel")
    ));
}

#[test]
fn should_convert_widened_and_narrowed_numeric_types_automatically() {
    let older =
        Schema::parse("struct Metrics { small: u8, signed: i16, shrink: u32, cross: u8 }").unwrap();
    let newer =
        Schema::parse("struct Metrics { small: u32, signed: i64, shrink: u16, cross: i16 }")
            .unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    for direction in [Direction::Up, Direction::Down] {
        let conversions = migration.resolve_all_conversions(direction);

        assert_eq!(conversions.len(), 1);
        assert!(conversions[0].is_automatic(), "{direction:?}");
    }

    let float_older = Schema::parse("struct Ratio { value: f32 }").unwrap();
    let float_newer = Schema::parse("struct Ratio { value: f64 }").unwrap();
    let float_migration = TypeMigration::new(&float_older, &float_newer, &rules).unwrap();

    assert!(float_migration.resolve_all_conversions(Direction::Up)[0].is_automatic());
    assert!(!float_migration.resolve_all_conversions(Direction::Down)[0].is_automatic());
}

#[test]
fn should_convert_optional_and_nullable_field_transitions_automatically() {
    let older = Schema::parse("struct Record { a: u16, b?: string, c: u8?, d?: bool? }").unwrap();
    let newer = Schema::parse("struct Record { a?: u16, b: string?, c?: u8, d: bool }").unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    for direction in [Direction::Up, Direction::Down] {
        let conversions = migration.resolve_all_conversions(direction);

        assert_eq!(conversions.len(), 1);
        assert!(conversions[0].is_automatic(), "{direction:?}");
    }
}

#[test]
fn should_convert_union_variant_payload_evolution_automatically() {
    let older =
        Schema::parse("union Event { Ping, Text(string), Error { code: u16, detail?: string } }")
            .unwrap();
    let newer = Schema::parse(
        "union Event { Ping { note?: string }, Text { value: string, tag?: u8 }, Error(u16) }",
    )
    .unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    for direction in [Direction::Up, Direction::Down] {
        let conversions = migration.resolve_all_conversions(direction);

        assert_eq!(conversions.len(), 1);
        assert!(conversions[0].is_automatic(), "{direction:?}");
    }
}

#[test]
fn should_align_fields_moved_into_or_out_of_local_flattened_structs() {
    let older = Schema::parse("struct Outer { a: u8, b: string }").unwrap();
    let newer =
        Schema::parse("struct Inner { a: u8 }\nstruct Outer { flatten inner: Inner, b: string }")
            .unwrap();
    let rules = VersionMigration::default();
    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();

    for direction in [Direction::Up, Direction::Down] {
        let conversions = migration.resolve_all_conversions(direction);
        let outer = conversions
            .iter()
            .find(|c| c.newer().name == "Outer")
            .expect("Outer conversion");

        assert!(outer.is_automatic(), "{direction:?}");
    }
}

#[test]
fn should_keep_struct_automatic_with_field_level_manual_rule() {
    let older = Schema::parse("struct Item { id: u16 }").unwrap();
    let newer = Schema::parse("struct Item { id: u16, computed: string }").unwrap();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, "Item.computed", "manual field");
    responses.insert(ResponseSection::Down, "conversion", "allow");

    let rules = MigrationSurvey::new(&older, &newer, &responses)
        .resolve()
        .expect("field-level manual response resolves");

    assert_eq!(
        rules.up.rules,
        [Rule::Manual {
            path: "Item.computed".to_owned()
        }]
    );

    let migration = TypeMigration::new(&older, &newer, &rules).unwrap();
    let up = migration.resolve_all_conversions(Direction::Up);

    assert_eq!(up.len(), 1);
    assert!(up[0].is_automatic());
    assert!(rules.up.is_field_manual("Item.computed"));
}

#[test]
fn should_skip_survey_questions_when_both_directions_are_manual() {
    let older = Schema::parse("struct OldName { a: u8, b: string }").unwrap();
    let newer = Schema::parse("struct NewName { x: u32, y: bool }").unwrap();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, "conversion", "manual");
    responses.insert(ResponseSection::Down, "conversion", "manual");

    let rules = MigrationSurvey::new(&older, &newer, &responses)
        .resolve()
        .expect("manual mode skips all rename and field questions");

    assert_eq!(rules.up.mode, ConversionMode::Manual);
    assert_eq!(rules.down.mode, ConversionMode::Manual);
    assert_eq!(rules.renames, Vec::new());
    assert_eq!(rules.up.rules, Vec::new());
    assert_eq!(rules.down.rules, Vec::new());
}
