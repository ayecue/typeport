use std::path::PathBuf;

use crate::support::command::Typeport;
use crate::support::fixture::Fixture;

#[test]
fn should_reject_missing_stale_and_orphaned_notes() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/notes/ruler");
    let _ = std::fs::remove_dir_all(&folder);

    Fixture::copy(&Fixture::find("tests/typedef/fixtures/ruler"), &folder);

    let notes = folder.join(".history/1.notes");
    let original = std::fs::read_to_string(&notes).unwrap();

    std::fs::remove_file(&notes).unwrap();

    let check = || {
        let output = Typeport::run(&["check", folder.to_str().unwrap()]);

        assert!(!output.status.success());
        assert!(
            Typeport::read_errors(&output).contains(".notes"),
            "{}",
            Typeport::read_errors(&output)
        );
    };

    check();
    std::fs::write(&notes, original.replace("1.1", "1.9")).unwrap();
    check();
    std::fs::write(&notes, original).unwrap();
    std::fs::write(folder.join(".history/2.notes"), "# 2.0\n").unwrap();
    check();
}

#[test]
fn should_check_schema_and_protocol_folders_alike() {
    let output = Typeport::run(&[
        "check",
        &Fixture::find("tests/typedef/fixtures/gauge")
            .display()
            .to_string(),
        &Fixture::find("tests/duplex/fixtures/vault")
            .display()
            .to_string(),
    ]);

    assert!(
        output.status.success(),
        "{}",
        Typeport::read_errors(&output)
    );
}

#[test]
fn should_name_the_commit_command_for_an_edited_model() {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("typeport-cli/ruler");

    let _ = std::fs::remove_dir_all(&folder);

    Fixture::copy(&Fixture::find("tests/typedef/fixtures/ruler"), &folder);

    let model = folder.join("model.schema");
    let source = std::fs::read_to_string(&model).expect("the model");

    std::fs::write(&model, format!("{source}\nstruct Added {{}}\n")).expect("the edit");

    let output = Typeport::run(&["check", &folder.display().to_string()]);

    assert!(!output.status.success());
    assert!(
        Typeport::read_errors(&output)
            .contains(&format!("run `typeport commit {}`", folder.display())),
        "{}",
        Typeport::read_errors(&output)
    );
}
