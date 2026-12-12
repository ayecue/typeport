use crate::support::release::{LOCK_FILE, create_definitions};
use crate::support::{Fixture, create_fixture};

#[test]
fn should_lock_the_open_definitions_of_the_plan_after_writing_the_edits() {
    let fixture = create_definitions(LOCK_FILE);
    let repository = fixture.repository();

    Fixture::prepare(&repository).unwrap().save(false).unwrap();

    assert_eq!(fixture.read("locked.txt"), "protocols/io\n");
    assert!(fixture.read("protocols/io/CHANGELOG.md").contains("## 1.1"));
}

#[test]
fn should_print_the_lock_command_of_a_dry_run_without_running_it() {
    let fixture = create_definitions(LOCK_FILE);
    let preparation = Fixture::prepare(&fixture.repository()).unwrap();

    assert_eq!(
        preparation
            .locks
            .iter()
            .map(|lock| lock.command.as_str())
            .collect::<Vec<_>>(),
        ["printf '%s\n' protocols/io >> locked.txt"]
    );
    preparation.save(true).unwrap();
    assert!(!fixture.exists("locked.txt"));
}

#[test]
fn should_run_no_lock_command_for_a_plan_without_definitions() {
    let fixture = create_fixture();

    fixture
        .write_diamond()
        .write_file("reman.toml", &format!("{}{LOCK_FILE}", Fixture::ROOT_FILE))
        .write_change_file("core", &[("core", "minor")], "Core.");

    let preparation = Fixture::prepare(&fixture.repository()).unwrap();

    assert!(preparation.locks.is_empty());
    preparation.save(false).unwrap();
    assert!(!fixture.exists("locked.txt"));
}

#[test]
fn should_name_a_failed_lock_command_and_its_output() {
    let fixture = create_definitions(
        "[languages.duplex]\nlock = \"echo cannot lock {folders} >&2; exit 3\"\n",
    );
    let error = Fixture::prepare(&fixture.repository())
        .unwrap()
        .save(false)
        .unwrap_err()
        .to_string();

    assert!(
        error.starts_with("`echo cannot lock protocols/io >&2; exit 3` failed"),
        "{error}"
    );
    assert!(error.ends_with("cannot lock protocols/io\n"), "{error}");
}

#[test]
fn should_refuse_to_release_an_open_definition_without_a_lock_command() {
    let fixture = create_definitions("");
    let error = Fixture::prepare(&fixture.repository())
        .err()
        .unwrap()
        .to_string();

    assert_eq!(
        error,
        "duplex/io 1.1 is open; set `lock` in [languages.duplex] to lock it on release"
    );
}

#[test]
fn should_lock_the_schemas_a_planned_protocol_imports_before_it() {
    let fixture = create_fixture();

    fixture
        .write_file("reman.toml", &format!("{}{LOCK_FILE}", Fixture::ROOT_FILE))
        .write_file(
            "protocols/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\n",
        )
        .write_file("schemas/reman.toml", "[workspace]\nlanguage = \"schema\"\n");

    for (folder, model, text) in [
        (
            "protocols/report",
            "model.protocol",
            "use core 1.0;\nuse doctor as report;\n",
        ),
        ("schemas/doctor", "model.schema", "use typedef 1.0;\n"),
    ] {
        fixture
            .write_file(&format!("{folder}/{model}"), text)
            .write_file(&format!("{folder}/.history/1.notes"), "# 1.0 (open)\n")
            .write_file(
                &format!("{folder}/reman.toml"),
                "[project]\nkind = \"library\"\n",
            )
            .write_file(&format!("{folder}/CHANGELOG.md"), "# changes\n");
    }

    fixture
        .write_release_record()
        .commit()
        .write_change_file("report", &[("report", "patch")], "Report.")
        .write_change_file("doctor", &[("doctor", "patch")], "Doctor.");

    Fixture::prepare(&fixture.repository())
        .unwrap()
        .save(false)
        .unwrap();

    assert_eq!(
        fixture.read("locked.txt"),
        "schemas/doctor\nprotocols/report\n"
    );
}
