use typedef_schema::{
    CommitAction, FillResolution, MigrationResponseTable, MigrationSurvey, ResponseSection, Schema,
    Version,
};

use crate::support::history::ModelFolder;

const OLDER: &str = "enum Level { Low, High }\nstruct Task { client: string, level: Level, optional?: string, defaulted: string = \"x\" }";
const NEWER: &str = "enum Level { Low, High }\nstruct Task { client: string, level: Level, optional?: string, defaulted: string = \"x\", owner: string, priority: u8, retries: u8 }";

#[test]
fn should_classify_filled_mandatory_additions_as_a_minor() {
    let folder = ModelFolder::new("filled-minor", OLDER);
    let mut initial = folder.load();

    initial.commit(&MigrationResponseTable::default()).unwrap();
    initial.lock().unwrap();
    folder.write_model(NEWER);

    let mut history = folder.load();
    let draft = history.draft().expect("a draft minor");

    assert_eq!(draft.version, Version::new(1, 1));
    assert_eq!(draft.fills, ["Task.owner", "Task.priority", "Task.retries"]);

    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, "Task.owner", "copy client");
    responses.insert(
        ResponseSection::Up,
        "Task.priority",
        "map level Low=1,High=2",
    );
    responses.insert(ResponseSection::Up, "Task.retries", "constant 3");

    assert_eq!(
        history.plan_commit_with(&responses).unwrap(),
        CommitAction::Create(Version::new(1, 1))
    );
    history.commit(&responses).unwrap();

    let migration = history
        .history()
        .open()
        .and_then(|record| record.migration.as_ref())
        .expect("the minor migration");

    assert_eq!(migration.up.rules.len(), 3);
}

#[test]
fn should_turn_a_minor_fill_survey_into_a_major_on_response() {
    let older = Schema::parse(OLDER).unwrap();
    let newer = Schema::parse(NEWER).unwrap();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, "Task.owner", "major");

    let resolution = MigrationSurvey::new(&older, &newer, &responses)
        .resolve_fills(&["Task.owner".to_owned()])
        .unwrap();

    assert_eq!(resolution, FillResolution::Major);
}

#[test]
fn should_reject_minor_fills_with_unreadable_sources() {
    for source in ["copy optional", "copy defaulted", "copy missing"] {
        let error = resolve_fill("Task.owner", source, OLDER, NEWER);

        assert!(error.contains("without a default"), "{error}");
    }
}

#[test]
fn should_reject_a_non_exhaustive_or_duplicate_minor_map() {
    for source in ["map level Low=1", "map level Low=1,Low=2"] {
        let error = resolve_fill("Task.priority", source, OLDER, NEWER);

        assert!(error.contains("mapping every value"), "{error}");
    }
}

#[test]
fn should_reject_minor_fill_values_of_the_wrong_type() {
    for (path, source) in [
        ("Task.owner", "copy level"),
        ("Task.owner", "constant 3"),
        ("Task.priority", "constant \"many\""),
        ("Task.priority", "map level Low=\"low\",High=2"),
        ("Task.priority", "map client root=1"),
    ] {
        resolve_fill(path, source, OLDER, NEWER);
    }
}

fn resolve_fill(path: &str, response: &str, older: &str, newer: &str) -> String {
    let older = Schema::parse(older).unwrap();
    let newer = Schema::parse(newer).unwrap();
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Up, path, response);

    MigrationSurvey::new(&older, &newer, &responses)
        .resolve_fills(&[path.to_owned()])
        .expect_err("the fill is invalid")
        .to_string()
}
