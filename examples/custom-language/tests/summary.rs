use std::path::PathBuf;

use crate::support::command::Summary;
use crate::support::fixture::Fixture;

#[test]
fn should_generate_the_registered_language_from_schema_and_protocol_folders() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-summary");

    let _ = std::fs::remove_dir_all(&folder);

    let output = Summary::run(&[
        "generate",
        "summary",
        &Fixture::find("tests/typedef/fixtures/gauge"),
        &Fixture::find("tests/duplex/fixtures/login"),
        "--role",
        "client",
        "--option",
        "heading=Types of",
        "--out",
        &folder.display().to_string(),
    ]);

    assert!(output.status.success(), "{}", Summary::read_errors(&output));
    assert_eq!(
        std::fs::read_to_string(folder.join("gauge.txt")).expect("the schema's summary"),
        "Types of gauge 1.1\nimport ruler\ntype Gauge\ntype Reading\n"
    );
    assert!(
        std::fs::read_to_string(folder.join("login.client.txt"))
            .expect("the protocol's summary")
            .starts_with(
                "Types of login 1.0 for the client (member)\nprotocol Login\nclient Member\n"
            )
    );
}

#[test]
fn should_offer_only_the_registered_language() {
    let output = Summary::run(&[
        "generate",
        "ts",
        &Fixture::find("tests/typedef/fixtures/gauge"),
    ]);

    assert!(!output.status.success());
    assert!(
        Summary::read_errors(&output).contains("[possible values: summary]"),
        "{}",
        Summary::read_errors(&output)
    );
}

#[test]
fn should_reject_what_the_language_doesnt_support() {
    let output = Summary::run(&[
        "generate",
        "summary",
        &Fixture::find("tests/typedef/fixtures/gauge"),
        "--codec",
        "json",
    ]);

    assert_eq!(
        Summary::read_errors(&output).trim(),
        "the `summary` generator has no `json` codec; its codecs are none"
    );
}

#[test]
fn should_run_the_history_commands() {
    let output = Summary::run(&["check", &Fixture::find("tests/typedef/fixtures/gauge")]);

    assert!(output.status.success(), "{}", Summary::read_errors(&output));
}
