use std::path::PathBuf;

use reman_es_core::{Command, Ecosystem, VersionScheme};
use reman_es_typeport::DefinitionEcosystem;

#[test]
fn should_preserve_spaces_in_each_folder_argument() {
    let options = toml::from_str("lock = 'typeport lock {folders} --confirmed'").unwrap();
    let folders = [PathBuf::from("a b/first"), PathBuf::from("second")];
    let ecosystem = DefinitionEcosystem::SCHEMA;

    ecosystem.check_options(&options).unwrap();
    assert_eq!(
        ecosystem.lock_command(&options, &folders).unwrap(),
        Command::new("typeport", PathBuf::new()).arguments([
            "lock",
            "a b/first",
            "second",
            "--confirmed"
        ])
    );
}

#[test]
fn should_require_a_lock_command_only_for_release() {
    let ecosystem = DefinitionEcosystem::DUPLEX;
    let options = toml::Table::new();

    ecosystem.check_options(&options).unwrap();

    let error = ecosystem.lock_command(&options, &[]).unwrap_err();

    assert_eq!(
        error.to_string(),
        "set `lock` in [languages.duplex] to lock it on release"
    );
}

#[test]
fn should_reject_unknown_options_and_missing_folder_arguments() {
    for input in [
        "command = 'typeport lock {folders}'",
        "lock = 'typeport lock'",
        "lock = 5",
    ] {
        let options = toml::from_str(input).unwrap();

        assert!(DefinitionEcosystem::SCHEMA.check_options(&options).is_err());
    }
}
