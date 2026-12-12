use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn find_fixture(path: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
        .display()
        .to_string()
}

fn run_summary(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_typeport-summary"))
        .args(arguments)
        .output()
        .expect("typeport-summary runs")
}

fn read_errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn should_generate_the_registered_language_from_schema_and_protocol_folders() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-summary");

    let _ = std::fs::remove_dir_all(&folder);

    let output = run_summary(&[
        "generate",
        "summary",
        &find_fixture("libs/typedef/fixtures/gauge"),
        &find_fixture("libs/duplex/fixtures/login"),
        "--role",
        "client",
        "--option",
        "heading=Types of",
        "--out",
        &folder.display().to_string(),
    ]);

    assert!(output.status.success(), "{}", read_errors(&output));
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
    let output = run_summary(&[
        "generate",
        "ts",
        &find_fixture("libs/typedef/fixtures/gauge"),
    ]);

    assert!(!output.status.success());
    assert!(
        read_errors(&output).contains("[possible values: summary]"),
        "{}",
        read_errors(&output)
    );
}

#[test]
fn should_reject_what_the_language_doesnt_support() {
    let output = run_summary(&[
        "generate",
        "summary",
        &find_fixture("libs/typedef/fixtures/gauge"),
        "--codec",
        "json",
    ]);

    assert_eq!(
        read_errors(&output).trim(),
        "the `summary` generator has no `json` codec; its codecs are none"
    );
}

#[test]
fn should_run_the_history_commands() {
    let output = run_summary(&["check", &find_fixture("libs/typedef/fixtures/gauge")]);

    assert!(output.status.success(), "{}", read_errors(&output));
}
