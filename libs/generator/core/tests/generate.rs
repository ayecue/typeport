use std::path::PathBuf;

use typeport_generator_core::{CodecSet, MigrationMode, Role, Target};

use crate::support::fixture::Fixture;
use crate::support::generator::TestGenerator;

#[test]
fn should_name_the_registered_languages_for_an_unknown_language() {
    let target = Target::new("go", Vec::new(), PathBuf::from("."));
    let error = TestGenerator::create_registry()
        .generate(&target)
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "unknown language `go`; the languages are `listing`"
    );
}

#[test]
fn should_reject_what_the_language_doesnt_support() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    target.codecs = CodecSet::new(["json"]);

    let codec = TestGenerator::create_registry()
        .generate(&target)
        .unwrap_err();

    target.codecs = CodecSet::default();
    target.role = Some(Role::Provider);

    let role = TestGenerator::create_registry()
        .generate(&target)
        .unwrap_err();

    assert_eq!(
        codec.to_string(),
        "the `listing` generator has no `json` codec; its codecs are `binary`"
    );
    assert_eq!(
        role.to_string(),
        "the `listing` generator doesn't write the `provider` role; its roles are `client`"
    );
}

#[test]
fn should_reject_options_the_language_doesnt_know() {
    let mut target = Target::new("listing", Vec::new(), PathBuf::from("."));

    target
        .insert_option("namespace=\"A\"")
        .expect("the option is set");

    let error = TestGenerator::create_registry()
        .generate(&target)
        .unwrap_err()
        .to_string();

    assert!(
        error.starts_with("the options of the `listing` target: unknown field `namespace`"),
        "{error}"
    );
}

#[test]
fn should_pass_a_schema_folder_with_its_imports_and_codecs() {
    let mut target = Target::new(
        "listing",
        vec![Fixture::find("tests/typedef/fixtures/gauge")],
        PathBuf::from("out"),
    );

    target.codecs = CodecSet::new(["binary"]);
    target
        .insert_option("prefix=x-")
        .expect("the option is set");

    assert_eq!(
        TestGenerator::generate(&target),
        [(
            "x-gauge.txt".to_owned(),
            "schema gauge 1.1 minor=1 codecs=[\"binary\"] imports=[\"ruler\"] revision=Some(1)"
                .to_owned()
        )]
    );
}

#[test]
fn should_pair_each_older_major_with_the_next_for_migrations() {
    let mut target = Target::new(
        "listing",
        vec![
            Fixture::find("tests/typedef/fixtures/migration"),
            Fixture::find("tests/duplex/fixtures/calculator"),
        ],
        PathBuf::from("out"),
    );

    target.migrations = true;
    target.role = Some(Role::Client);

    let files = TestGenerator::generate(&target);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(
        names,
        [
            "migration.txt",
            "migration@1.migration.txt",
            "calculator.txt",
            "calculator@1.txt.migration.txt"
        ]
    );
    assert_eq!(
        files[1].1,
        "migration@1 -> migration (migration 1.0 and 2.0)"
    );
    assert_eq!(files[2].1, "protocol calculator 2.0 for the client (user)");
}

#[test]
fn should_generate_an_older_major_when_the_target_selects_it() {
    let mut target = Target::new(
        "listing",
        vec![Fixture::find("tests/duplex/fixtures/calculator")],
        PathBuf::from("out"),
    );

    target.major = Some(1);
    target.role = Some(Role::Client);

    assert_eq!(
        TestGenerator::generate(&target),
        [(
            "calculator.txt".to_owned(),
            "protocol calculator 1.1 for the client (user)".to_owned()
        )]
    );

    target.major = Some(3);

    assert!(
        TestGenerator::create_registry()
            .generate(&target)
            .unwrap_err()
            .to_string()
            .ends_with("the history has no versions of 3.x")
    );
}

#[test]
fn should_refuse_a_protocol_target_without_a_role() {
    let target = Target::new(
        "listing",
        vec![Fixture::find("tests/duplex/fixtures/calculator")],
        PathBuf::from("out"),
    );

    let error = TestGenerator::create_registry()
        .generate(&target)
        .unwrap_err()
        .to_string();

    assert!(
        error.ends_with(
            "a protocol's module serves one role; set `role = \"client\"` or `role = \"provider\"`"
        ),
        "{error}"
    );
}

#[test]
fn should_emit_older_types_only_in_types_only_migration_mode() {
    let mut target = Target::new(
        "listing",
        vec![
            Fixture::find("tests/typedef/fixtures/migration"),
            Fixture::find("tests/duplex/fixtures/calculator"),
        ],
        PathBuf::from("out"),
    );

    target.migrations = true;
    target.migration_mode = MigrationMode::TypesOnly;
    target.role = Some(Role::Client);

    let files = TestGenerator::generate(&target);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();

    assert_eq!(
        names,
        [
            "migration.txt",
            "migration@1.txt",
            "calculator.txt",
            "calculator@1.txt"
        ]
    );
}
