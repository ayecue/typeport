use std::path::{Path, PathBuf};

use typeport_generator_core::{CodecSet, GenerationConfig, MigrationMode, Role, Target};

#[test]
fn should_read_the_targets_of_typeport_toml_relative_to_the_file() {
    let targets = GenerationConfig::parse(
        r#"
        roots = ["schemas"]

        [[target]]
        language = "listing"
        folders = ["schemas/gauge"]
        output = "generated"
        codecs = ["binary"]
        role = "client"
        migrations = true

        [target.options]
        prefix = "x-"
        "#,
        Path::new("/project"),
    )
    .expect("the configuration parses");
    let target = &targets[0];

    assert_eq!(
        (
            target.language.as_str(),
            target.folders.clone(),
            target.roots.clone(),
            target.output.clone(),
        ),
        (
            "listing",
            vec![PathBuf::from("/project/schemas/gauge")],
            vec![PathBuf::from("/project/schemas")],
            PathBuf::from("/project/generated"),
        )
    );
    assert_eq!(
        (target.codecs.clone(), target.role, target.migrations),
        (CodecSet::new(["binary"]), Some(Role::Client), true)
    );
    assert_eq!(target.options["prefix"].as_str(), Some("x-"));
}

#[test]
fn should_reject_unknown_fields_and_codecs_listed_twice() {
    let unknown = GenerationConfig::parse(
        "[[target]]\nlanguage = \"listing\"\nfolders = []\noutput = \".\"\nnamespace = \"A\"\n",
        Path::new("."),
    );
    let twice = GenerationConfig::parse(
        "[[target]]\nlanguage = \"listing\"\nfolders = []\noutput = \".\"\ncodecs = [\"json\", \"json\"]\n",
        Path::new("."),
    );

    assert!(unknown.unwrap_err().contains("unknown field `namespace`"));
    assert_eq!(twice.unwrap_err(), "the codec `json` is listed twice");
}

#[test]
fn should_set_options_from_assignments_as_toml_values_or_strings() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    for assignment in ["prefix=x-", "count=3", "packages.\"@a/b\"=\"./b.js\""] {
        target.insert_option(assignment).expect("the option is set");
    }

    assert_eq!(
        target.options.to_string(),
        "count = 3\nprefix = \"x-\"\n\n[packages]\n\"@a/b\" = \"./b.js\"\n"
    );
}

#[test]
fn should_parse_migration_modes_and_explicit_migration_pairs() {
    let targets = GenerationConfig::parse(
        r#"
        [[target]]
        language = "listing"
        folders = ["a"]
        output = "out"
        migrations = "manual"
        migration_pairs = [[1, 3], [2, 3]]

        [[target]]
        language = "listing"
        folders = ["b"]
        output = "out"
        migrations = "types"

        [[target]]
        language = "listing"
        folders = ["c"]
        output = "out"
        migrations = "none"
        "#,
        Path::new("/project"),
    )
    .expect("migration modes parse");

    assert!(targets[0].migrations);
    assert_eq!(targets[0].migration_mode, MigrationMode::Manual);
    assert_eq!(targets[0].migration_pairs, vec![(1, 3), (2, 3)]);

    assert!(targets[1].migrations);
    assert_eq!(targets[1].migration_mode, MigrationMode::TypesOnly);
    assert_eq!(targets[1].migration_pairs, Vec::new());

    assert!(!targets[2].migrations);
    assert_eq!(targets[2].migration_mode, MigrationMode::Automatic);
}
