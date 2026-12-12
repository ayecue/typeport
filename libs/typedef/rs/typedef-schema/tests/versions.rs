use typedef_schema::{Schema, TypeKind, Version, VersionHistory};

use crate::support::versions::{SETTINGS_1_0, SETTINGS_1_1, describe_error};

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
