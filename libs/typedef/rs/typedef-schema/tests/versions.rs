use typedef_schema::{
    AdditionTable, Entry, EntryKind, Payload, Schema, SchemaAdditionRecorder, TypeKind, Version,
    VersionHistory,
};

use crate::support::versions::{LEVEL, SETTINGS_1_0, SETTINGS_1_1, SchemaRoot, describe_error};

#[test]
fn should_require_a_major_for_a_change_in_string_encoding() {
    let old = "struct Text { entries: list<record<string, string?>> }";
    let check = |new| {
        VersionHistory::<Schema>::from_sources(
            "text",
            &[(Version::new(1, 0), old), (Version::new(1, 1), new)],
        )
    };

    check("struct Text { entries: list<record<string<utf8>, string<utf8>?>> }").unwrap();
    for new in [
        "struct Text { entries: list<record<string<utf16le>, string?>> }",
        "struct Text { entries: list<record<string, string<utf16le>?>> }",
    ] {
        assert!(describe_error(check(new)).contains("changes the type"));
    }
}

#[test]
fn should_keep_the_origin_minor_when_resolving_a_qualified_field() {
    let root = SchemaRoot::new(
        "qualified-field",
        &[
            LEVEL,
            (
                "level",
                "1.1",
                "enum Level { Warning, Error }\nconst MAX: u32 = 5;\nstruct Limit { level: Level = Warning, count: u32 = 0 }",
            ),
        ],
    );
    let schema = Schema::parse_in("use level 1.1 as l;", &mut root.library()).unwrap();
    let entry = Entry::new(EntryKind::FIELD, "l.Limit.count", vec![]);
    let mut additions = AdditionTable::default();

    SchemaAdditionRecorder::new(&schema)
        .add_entries(&mut additions, &[entry], 2)
        .unwrap();

    let TypeKind::Struct { fields, .. } = &schema.find_declaration("l.Limit").unwrap().kind else {
        panic!("a struct");
    };

    assert_eq!(additions.resolve_field_minor(&fields[0]), 0);
    assert_eq!(additions.resolve_field_minor(&fields[1]), 1);
}

#[test]
fn should_resolve_added_items_by_their_full_path_and_skip_children_of_new_items() {
    let schema = Schema::parse(
        "struct Old { value: u32 }
         struct New { value: u32 }
         union Event { Old { value: u32 }, New { value: u32 } }
         enum State { Old, New }",
    )
    .unwrap();
    let entries = [
        (EntryKind::FIELD, "Old.value"),
        (EntryKind::FIELD, "New.value"),
        (EntryKind::FIELD, "Event.Old.value"),
        (EntryKind::FIELD, "Event.New.value"),
        (EntryKind::VARIANT, "Event.New"),
        (EntryKind::MEMBER, "State.New"),
        (EntryKind::STRUCT, "New"),
    ]
    .map(|(kind, path)| Entry::new(kind, path, vec![]));
    let mut additions = AdditionTable::default();

    SchemaAdditionRecorder::new(&schema)
        .add_entries(&mut additions, &entries, 3)
        .unwrap();

    for (name, minor) in [("Old", 3), ("New", 0)] {
        let TypeKind::Struct { fields, .. } = &schema.find_declaration(name).unwrap().kind else {
            panic!("a struct");
        };

        assert_eq!(additions.resolve_field_minor(&fields[0]), minor);
    }

    let TypeKind::Union(variants) = &schema.find_declaration("Event").unwrap().kind else {
        panic!("a union");
    };

    for (variant, (minor, field_minor)) in variants.iter().zip([(0, 3), (3, 0)]) {
        let Payload::Fields(fields) = &variant.payload else {
            panic!("variant fields")
        };

        assert_eq!(additions.resolve_variant_minor(variant), minor);
        assert_eq!(additions.resolve_field_minor(&fields[0]), field_minor);
    }

    let TypeKind::Enumeration(members) = &schema.find_declaration("State").unwrap().kind else {
        panic!("an enumeration");
    };

    assert_eq!(additions.resolve_member_minor(&members[0]), 0);
    assert_eq!(additions.resolve_member_minor(&members[1]), 3);
}

#[test]
fn should_reject_an_added_item_of_the_wrong_kind_or_parent() {
    let schema = Schema::parse("enum State { Open, Closed }").unwrap();
    let recorder = SchemaAdditionRecorder::new(&schema);

    for (kind, path, item) in [
        (EntryKind::VARIANT, "State.Open", "variant"),
        (EntryKind::FIELD, "State.Open", "field"),
        (EntryKind::MEMBER, "Other.Open", "member"),
    ] {
        let entry = Entry::new(kind, path, vec![]);
        let error = recorder
            .add_entries(&mut AdditionTable::default(), &[entry], 2)
            .unwrap_err();

        assert_eq!(
            error.to_string(),
            format!("the entry `{path}` is invalid: a missing added {item}")
        );
    }
}

#[test]
fn should_follow_type_references_when_declarations_change_order() {
    let versions = VersionHistory::<Schema>::from_sources(
        "settings",
        &[
            (
                Version::new(1, 0),
                "struct Settings { level: Level } enum Level { Low }",
            ),
            (
                Version::new(1, 1),
                "enum Level { Low, High } struct Settings { level: Level }",
            ),
        ],
    )
    .unwrap();
    let latest = versions.latest().unwrap();
    let TypeKind::Enumeration(members) = &latest.definition.find_declaration("Level").unwrap().kind
    else {
        panic!("an enumeration");
    };

    assert_eq!(latest.additions.resolve_member_minor(&members[1]), 1);
}

#[test]
fn should_record_the_minor_that_introduced_each_field_and_member() {
    let versions = VersionHistory::<Schema>::from_sources(
        "settings",
        &[
            (Version::new(1, 0), SETTINGS_1_0),
            (Version::new(1, 1), SETTINGS_1_1),
        ],
    )
    .expect("the versions to load");
    let latest = versions.latest().expect("a latest version");
    let settings = latest
        .definition
        .find_declaration("Settings")
        .expect("Settings");
    let level = latest.definition.find_declaration("Level").expect("Level");
    let TypeKind::Struct { fields, .. } = &settings.kind else {
        panic!("a struct");
    };
    let TypeKind::Enumeration(members) = &level.kind else {
        panic!("an enumeration");
    };

    assert_eq!(latest.version, Version::new(1, 1));
    assert_eq!(
        fields
            .iter()
            .map(|field| latest.additions.resolve_field_minor(field))
            .collect::<Vec<_>>(),
        [0, 0, 1]
    );
    assert_eq!(
        members
            .iter()
            .map(|member| latest.additions.resolve_member_minor(member))
            .collect::<Vec<_>>(),
        [0, 0, 1]
    );
}

#[test]
fn should_reject_a_minor_removing_a_type_or_renaming_a_field() {
    let removal = "enum Level { Warning, Error }\nstruct Settings { name: string, level?: Level }\nstruct Other {}";
    let rename = "enum Level { Warning, Error }\nstruct Settings { title: string, level?: Level }\nstruct Unused {}";

    let messages = [removal, rename].map(|newer| {
        describe_error(VersionHistory::<Schema>::from_sources(
            "settings",
            &[
                (Version::new(1, 0), SETTINGS_1_0),
                (Version::new(1, 1), newer),
            ],
        ))
    });

    assert_eq!(
        messages,
        [
            "settings/1.1.schema:0:0: removes the type `Unused`; only a new major version (2.0) may do that",
            "settings/1.1.schema:2:19: renames the field `name` to `title`; only a new major version (2.0) may do that",
        ]
    );
}
