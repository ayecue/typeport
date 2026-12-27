use std::panic::{AssertUnwindSafe, catch_unwind};

use typedef_schema::{
    ConversionMode, DefinitionHistory, EntryKind, HistoryFolder, MigrationResponseTable, Rename,
    ResponseSection, Rule, Schema, SchemaLibrary, Version, VersionHistory,
};
use typedef_test_support::{HistoryRecorder, PanicMessage, TempRoot};

use crate::support::history_recorder::{MODEL_1_0, MODEL_1_1, QUESTION_1_0, QUESTION_2_0};

#[test]
fn should_record_versions_write_model_and_lock_only_completed_earlier_versions() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("orders");
    let mut library = root.library();

    HistoryRecorder::new(&mut library)
        .record::<Schema>(&folder, &[("1.0", MODEL_1_0), ("1.1", MODEL_1_1)]);

    assert_eq!(
        std::fs::read_to_string(folder.join("model.schema")).expect("the model file"),
        MODEL_1_1
    );

    let mut library = root.library();
    let history =
        DefinitionHistory::<Schema>::load(&folder, &mut library).expect("the history loads");
    let open = history
        .history()
        .open()
        .expect("the last version is left open");

    assert_eq!(open.version, Version::new(1, 1));

    let versions = VersionHistory::<Schema>::load(&folder).expect("loads as versions");

    assert_eq!(
        versions
            .versions()
            .iter()
            .map(|version| version.version)
            .collect::<Vec<_>>(),
        [Version::new(1, 0), Version::new(1, 1)]
    );
}

#[test]
fn should_leave_a_single_recorded_version_open() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("single");
    let mut library = root.library();

    HistoryRecorder::new(&mut library).record::<Schema>(&folder, &[("1.0", MODEL_1_0)]);

    let mut library = root.library();
    let history = DefinitionHistory::<Schema>::load(&folder, &mut library).expect("loads");

    assert_eq!(
        history.history().open().map(|file| file.version),
        Some(Version::new(1, 0))
    );
}

#[test]
fn should_create_only_the_folder_for_an_empty_model_list() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let mut library = root.library();
    let empty_folder = root.path().join("empty-models");

    HistoryRecorder::new(&mut library).record::<Schema>(&empty_folder, &[]);
    assert!(empty_folder.is_dir());
    assert!(!empty_folder.join("model.schema").exists());
    assert!(!empty_folder.join(".history").exists());
}

#[test]
fn should_panic_on_open_migration_questions_without_manual_or_explicit_responses() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("schema");
    let mut library = root.library();

    let panic = catch_unwind(AssertUnwindSafe(|| {
        HistoryRecorder::new(&mut library)
            .record::<Schema>(&folder, &[("1.0", QUESTION_1_0), ("2.0", QUESTION_2_0)]);
    }))
    .expect_err("a rename and a fill without responses leave open questions");

    let text = PanicMessage::text(panic.as_ref());

    assert!(text.contains("open migration questions"), "{text}");
    assert!(text.contains("Item.old_name"), "{text}");
    assert!(
        text.contains(folder.to_str().expect("utf8 folder path")),
        "{text}"
    );

    let history_folder = HistoryFolder::load(&folder).expect("loads recorded history folder");
    let files = history_folder.files();

    assert_eq!(files.len(), 1);
    assert_eq!(files[0].version, Version::new(1, 0));
    assert!(files[0].lock.is_some());
    assert!(history_folder.open().is_none());
    assert!(!folder.join(".history/2.data").exists());
}

#[test]
fn should_record_manual_defaults_for_open_migration_questions_when_requested() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("schema");
    let mut library = root.library();

    HistoryRecorder::new(&mut library)
        .with_manual_migrations()
        .record::<Schema>(&folder, &[("1.0", QUESTION_1_0), ("2.0", QUESTION_2_0)]);

    assert_eq!(
        std::fs::read_to_string(folder.join("model.schema")).expect("model file"),
        QUESTION_2_0
    );

    let history = VersionHistory::<Schema>::load(&folder).expect("the history loads");

    assert!(history.find_major(1).is_some());
    assert!(history.find_major(2).is_some());
    assert!(history.find_major(3).is_none());

    let migration = history.find_migration(2).expect("a migration to major 2");

    assert_eq!(
        migration.renames,
        [] as [Rename; 0],
        "rename questions use none"
    );
    assert_eq!(migration.down.mode, ConversionMode::Manual);
    assert_eq!(migration.down.rules, [] as [Rule; 0]);
    assert_eq!(migration.up.mode, ConversionMode::Automatic);
    assert!(matches!(
        migration.up.rules.split_first(),
        Some((Rule::Drop { path }, rest)) if path == "Item.old_name"
            && !rest.is_empty()
            && rest.iter().all(|rule| matches!(rule, Rule::Manual { path } if path == "Item"))
    ));

    let mut library = root.library();
    let mut committed = DefinitionHistory::<Schema>::load(&folder, &mut library).expect("loads");

    assert_eq!(
        committed.history().open().map(|file| file.version),
        Some(Version::new(2, 0))
    );
    committed.lock().expect("the recorded 2.0 can be locked");
    assert!(committed.history().open().is_none());
}

#[test]
fn should_use_explicit_responses_keyed_by_version_for_open_questions() {
    let mut explicit = MigrationResponseTable::default();

    explicit.insert(ResponseSection::Rename, "Item.old_name", "new_name");
    explicit.insert(ResponseSection::Up, "Item.added", "manual");
    explicit.insert(ResponseSection::Down, "conversion", "unavailable");

    let ok_root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let ok_folder = ok_root.path().join("schema");
    let mut ok_library = ok_root.library();

    HistoryRecorder::new(&mut ok_library)
        .with_responses("2.0", explicit.clone())
        .record::<Schema>(&ok_folder, &[("1.0", QUESTION_1_0), ("2.0", QUESTION_2_0)]);

    let versions = VersionHistory::<Schema>::load(&ok_folder).expect("loads explicit history");

    assert!(versions.find_major(1).is_some());
    assert!(versions.find_major(2).is_some());
    assert!(versions.find_major(3).is_none());

    let migration = versions.find_migration(2).expect("migration to major 2");

    assert_eq!(
        migration.renames,
        [Rename {
            kind: EntryKind::FIELD,
            path: "Item.new_name".to_owned(),
            previous_name: "old_name".to_owned(),
        }]
    );
    assert_eq!(migration.up.mode, ConversionMode::Automatic);
    assert_eq!(
        migration.up.rules,
        [Rule::Manual {
            path: "Item".to_owned(),
        }]
    );
    assert_eq!(migration.down.mode, ConversionMode::Unavailable);
    assert_eq!(migration.down.rules, [] as [Rule; 0]);

    let mut open_library = ok_root.library();
    let committed =
        DefinitionHistory::<Schema>::load(&ok_folder, &mut open_library).expect("loads");

    assert_eq!(
        committed.history().open().map(|file| file.version),
        Some(Version::new(2, 0))
    );

    let wrong_version_root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let wrong_folder = wrong_version_root.path().join("schema");
    let mut wrong_library = wrong_version_root.library();
    let panic = catch_unwind(AssertUnwindSafe(|| {
        HistoryRecorder::new(&mut wrong_library)
            .with_responses("9.0", explicit)
            .record::<Schema>(
                &wrong_folder,
                &[("1.0", QUESTION_1_0), ("2.0", QUESTION_2_0)],
            );
    }))
    .expect_err("responses stored under another version do not answer 2.0");

    let text = PanicMessage::text(panic.as_ref());

    assert!(text.contains("open migration questions"), "{text}");
    assert!(text.contains("Item.old_name"), "{text}");
}

#[test]
fn should_replace_only_the_responses_for_the_selected_version() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("versions");
    let mut second = MigrationResponseTable::default();
    let mut third = MigrationResponseTable::default();

    second.insert(ResponseSection::Rename, "Item.old_name", "new_name");
    second.insert(ResponseSection::Down, "conversion", "manual");
    third.insert(ResponseSection::Rename, "Item.new_name", "label");
    third.insert(ResponseSection::Down, "conversion", "unavailable");
    HistoryRecorder::new(&mut root.library())
        .with_responses("2.0", third.clone())
        .with_responses("3.0", third)
        .with_responses("2.0", second)
        .record::<Schema>(
            &folder,
            &[
                ("1.0", QUESTION_1_0),
                ("2.0", "struct Item { new_name: u8 }"),
                ("3.0", "struct Item { label: u8 }"),
            ],
        );

    let history = VersionHistory::<Schema>::load(&folder).expect("recorded versions load");

    assert_eq!(
        history.find_migration(2).unwrap().down.mode,
        ConversionMode::Manual
    );
    assert_eq!(
        history.find_migration(3).unwrap().down.mode,
        ConversionMode::Unavailable
    );
    for (major, previous, current) in [
        (2, "old_name", "Item.new_name"),
        (3, "new_name", "Item.label"),
    ] {
        assert_eq!(
            history.find_migration(major).unwrap().renames,
            [Rename {
                kind: EntryKind::FIELD,
                path: current.to_owned(),
                previous_name: previous.to_owned(),
            }]
        );
    }
}

#[test]
fn should_prefer_explicit_responses_over_manual_defaults() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("schema");
    let mut library = root.library();
    let mut explicit = MigrationResponseTable::default();

    explicit.insert(ResponseSection::Rename, "Item.old_name", "new_name");

    HistoryRecorder::new(&mut library)
        .with_manual_migrations()
        .with_responses("2.0", explicit)
        .record::<Schema>(&folder, &[("1.0", QUESTION_1_0), ("2.0", QUESTION_2_0)]);

    let versions = VersionHistory::<Schema>::load(&folder).expect("loads history");
    let migration = versions.find_migration(2).expect("migration to major 2");

    assert_eq!(
        migration.renames,
        [Rename {
            kind: EntryKind::FIELD,
            path: "Item.new_name".to_owned(),
            previous_name: "old_name".to_owned(),
        }]
    );
    assert_eq!(migration.down.mode, ConversionMode::Manual);
}

#[test]
fn should_reject_an_unparseable_version_string() {
    let mut library = SchemaLibrary::default();
    let with_responses_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = HistoryRecorder::new(&mut library)
            .with_responses("not-a-version", MigrationResponseTable::default());
    }))
    .expect_err("an invalid version in with_responses panics");

    assert!(PanicMessage::text(with_responses_panic.as_ref()).contains("a version such as `2.0`"));

    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("bad-version");
    let mut record_library = root.library();
    let record_panic = catch_unwind(AssertUnwindSafe(|| {
        HistoryRecorder::new(&mut record_library).record::<Schema>(&folder, &[("1", MODEL_1_0)]);
    }))
    .expect_err("an invalid version in record panics");

    assert!(
        PanicMessage::text(record_panic.as_ref()).contains("a version such as `1.0`"),
        "record panics on its version format expectation"
    );
    assert!(folder.is_dir());
    assert!(!folder.join("model.schema").exists());
}
