use std::path::PathBuf;

use typedef_commands::{Confirmation, FolderOperation, HistoryRunner, LockPlan, ResponseFile};
use typedef_schema::{
    MajorData, MigrationResponseTable, ResponseSection, Schema, SchemaLibrary, Version,
};
use typedef_test_support::{HistoryRecorder, TempRoot};

use crate::support::{SchemaHistory, StdoutCapture};

#[test]
fn should_commit_lock_and_check_models_through_runner_operations() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("orders");

    root.write("orders/model.schema", "struct Item { id: u32 }");

    let mut library = root.library();

    {
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        runner
            .run(
                FolderOperation::Commit {
                    confirmation: Confirmation::new(true),
                    responses: ResponseFile::default(),
                },
                &folder,
            )
            .expect("initial commit succeeds");
    }

    assert_eq!(
        SchemaHistory::load(&folder)
            .history()
            .open()
            .map(|file| file.version),
        Some(Version::new(1, 0))
    );

    {
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        runner
            .run(
                FolderOperation::Commit {
                    confirmation: Confirmation::new(true),
                    responses: ResponseFile::default(),
                },
                &folder,
            )
            .expect("no-change commit is idempotent");

        runner
            .run(FolderOperation::Status, &folder)
            .expect("status succeeds on open history");

        runner
            .run(
                FolderOperation::Lock {
                    with_imports: false,
                },
                &folder,
            )
            .expect("lock succeeds on clean open version");
    }

    assert!(SchemaHistory::load(&folder).history().open().is_none());

    {
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        runner
            .check(&folder)
            .expect("locked recorded history passes check");
        runner
            .run(FolderOperation::Status, &folder)
            .expect("status succeeds on locked history");
    }

    root.write(
        "orders/model.schema",
        "struct Item { id: u32, name: string = \"\" }\n",
    );

    let mut runner = HistoryRunner::<Schema>::new(&mut library);
    let unrecorded_minor = runner
        .run(FolderOperation::Check, &folder)
        .expect_err("unrecorded new minor fails check");

    assert_eq!(
        unrecorded_minor.to_string(),
        format!(
            "{}: the model describes the new minor 1.1; run `typeport commit {}` to record it",
            folder.join("model.schema").display(),
            folder.display()
        )
    );

    let draft_folder = root.path().join("draft");

    root.write("draft/model.schema", "struct Item { id: u32 }");

    let mut draft_runner = HistoryRunner::<Schema>::new(&mut library);

    draft_runner
        .run(
            FolderOperation::Commit {
                confirmation: Confirmation::new(true),
                responses: ResponseFile::default(),
            },
            &draft_folder,
        )
        .expect("initial commit creates open 1.0");

    root.write("draft/model.schema", "struct Item { id: u64 }");

    draft_runner
        .run(
            FolderOperation::Commit {
                confirmation: Confirmation::new(true),
                responses: ResponseFile::default(),
            },
            &draft_folder,
        )
        .expect("commit updates the open 1.0");
    draft_runner
        .check(&draft_folder)
        .expect("updated open version passes check");
}

#[test]
fn should_reject_non_terminal_commit_confirmation_and_open_question_without_responses() {
    crate::support::NonTerminal::run(|| {
        let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
        let folder = root.path().join("items");

        root.write("items/model.schema", "struct Item { id: u32 }");

        let mut library = root.library();
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        let create_error = runner
            .commit(
                &folder,
                Confirmation::new(false),
                MigrationResponseTable::default(),
            )
            .expect_err("creating a version without --confirmed fails on non-terminal");

        assert!(
            create_error
                .to_string()
                .starts_with(&format!("{}: ", folder.display())),
            "{create_error}"
        );
        assert!(
            create_error.to_string().ends_with(
                "Create 1.0? Without a terminal, run the command again with `--confirmed`."
            ),
            "{create_error}"
        );
        assert!(SchemaHistory::load(&folder).history().open().is_none());

        runner
            .commit(
                &folder,
                Confirmation::new(true),
                MigrationResponseTable::default(),
            )
            .expect("confirmed commit succeeds");

        runner.lock(&folder, false).expect("1.0 locks cleanly");
        root.write(
            "items/model.schema",
            "struct Item { new_id: u32, required_text: string }",
        );

        let questions_error = runner
            .commit(
                &folder,
                Confirmation::new(true),
                MigrationResponseTable::default(),
            )
            .expect_err("open migration questions without responses fail");
        let questions_text = questions_error.to_string();

        assert!(
            questions_text.starts_with(&format!(
                "{}: the migration has open questions:\n",
                folder.display()
            )),
            "{questions_text}"
        );
        assert!(
            questions_text.contains(
                "  [rename] \"Item.id\": `Item.id` was removed; is one of the added items its rename? (new_id / required_text / none)\n"
            ),
            "{questions_text}"
        );
        assert!(
            questions_text.ends_with("Pass the responses with `--responses <file>`."),
            "{questions_text}"
        );
        assert!(SchemaHistory::load(&folder).history().open().is_none());
    });
}

#[test]
fn should_guard_locking_open_imports_unless_with_imports_is_set_and_dedup_lock_plan() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let level_folder = root.record_schema("level", &[("1.0", "struct Limit { a: u8 }")]);
    let settings_folder = root.record_schema(
        "settings",
        &[("1.0", "use level 1.0;\nstruct S { limit: Limit }")],
    );

    let mut library = root.library();
    let mut runner = HistoryRunner::<Schema>::new(&mut library);
    let error = runner
        .lock(&settings_folder, false)
        .expect_err("locking importer with open imported pin fails without with_imports");

    assert_eq!(
        error.to_string(),
        format!(
            "{}: 1.0 pins `level` 1.0, which is open; lock it first, or pass `--with-imports`",
            settings_folder.display()
        )
    );
    assert!(
        SchemaHistory::load(&settings_folder)
            .history()
            .open()
            .is_some()
    );

    let mut plan = LockPlan::default();

    runner
        .plan_lock(&settings_folder, true, &mut plan)
        .expect("planning with imports succeeds");
    runner
        .plan_lock(&settings_folder, true, &mut plan)
        .expect("re-planning the same folder deduplicates writes");

    assert!(
        SchemaHistory::load(&settings_folder)
            .history()
            .open()
            .is_some()
    );
    plan.apply().expect("applying deferred locks writes them");

    assert!(
        SchemaHistory::load(&settings_folder)
            .history()
            .open()
            .is_none()
    );
    assert!(
        SchemaHistory::load(&level_folder)
            .history()
            .open()
            .is_none()
    );

    let already_locked_error = runner
        .lock(&level_folder, false)
        .expect_err("locking an already locked folder fails");

    assert_eq!(
        already_locked_error.to_string(),
        format!(
            "{}: no open version to lock",
            level_folder.join("model.schema").display()
        )
    );

    let empty_plan = LockPlan::default();

    empty_plan.apply().expect("empty lock plan applies cleanly");

    let missing_folder = root.path().join("does-not-exist");
    let missing_model = missing_folder.join("model.schema");
    let missing_error = runner
        .lock(&missing_folder, false)
        .expect_err("locking missing folder fails");
    let io_error = std::fs::read_to_string(&missing_model).expect_err("model file is missing");

    assert_eq!(
        missing_error.to_string(),
        format!("{}: {io_error}", missing_model.display())
    );
}

#[test]
fn should_diff_versions_and_report_missing_from_or_to_versions() {
    let folder_env = "TYPEPORT_DIFF_CHILD_FOLDER";

    if let Some(folder) = std::env::var_os(folder_env) {
        let folder = PathBuf::from(folder);
        let mut library = SchemaLibrary::default();
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        // Ends the harness line so the first diff line starts on its own line.
        println!();
        runner
            .run(
                FolderOperation::Diff {
                    from: Version::new(1, 0),
                    to: Version::new(2, 0),
                },
                &folder,
            )
            .expect("diff between 1.0 and 2.0 succeeds");

        return;
    }

    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("api");
    let mut responses = MigrationResponseTable::default();

    responses.insert(ResponseSection::Down, "conversion", "unavailable");

    let mut recorder_library = root.library();

    HistoryRecorder::new(&mut recorder_library)
        .with_responses("2.0", responses)
        .record::<Schema>(
            &folder,
            &[
                ("1.0", "struct Api { a: u32, old: string = \"\" }"),
                ("2.0", "struct Api { a: u32 }\nstruct Extra { z: u8 }"),
            ],
        );

    {
        let mut history = SchemaHistory::load(&folder);

        history.lock().expect("second version locks");
    }

    let stdout = StdoutCapture::run(
        "runner::should_diff_versions_and_report_missing_from_or_to_versions",
        &[(folder_env, folder.as_os_str())],
    );
    let diff_lines: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("- ") || line.starts_with("+ "))
        .collect();

    assert_eq!(diff_lines.len(), 3, "{stdout}");
    assert!(diff_lines[0].starts_with("- [3,\"Api.old\","), "{stdout}");
    assert_eq!(diff_lines[1], "+ [0,\"Extra\",null]", "{stdout}");
    assert!(diff_lines[2].starts_with("+ [3,\"Extra.z\","), "{stdout}");
    assert!(!stdout.contains("\"Api.a\""), "{stdout}");

    let mut library = root.library();
    let mut runner = HistoryRunner::<Schema>::new(&mut library);
    let missing_from = runner
        .print_difference(&folder, Version::new(9, 0), Version::new(8, 0))
        .expect_err("missing from version fails first");

    assert_eq!(
        missing_from.to_string(),
        format!("{}: the history has no version 9.0", folder.display())
    );

    let missing_to = runner
        .print_difference(&folder, Version::new(1, 0), Version::new(7, 0))
        .expect_err("missing to version fails");

    assert_eq!(
        missing_to.to_string(),
        format!("{}: the history has no version 7.0", folder.display())
    );
}

#[test]
fn should_print_records_from_history_data_files_and_fail_on_bad_or_missing_files() {
    let data_file_env = "TYPEPORT_RECORDS_CHILD_DATA_FILE";

    if let Some(data_file) = std::env::var_os(data_file_env) {
        let mut library = SchemaLibrary::default();
        let mut runner = HistoryRunner::<Schema>::new(&mut library);

        // Ends the harness line so the record header starts on its own line.
        println!();
        runner
            .run(FolderOperation::Show, &PathBuf::from(data_file))
            .expect("show data file succeeds");

        return;
    }

    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let test_name =
        "runner::should_print_records_from_history_data_files_and_fail_on_bad_or_missing_files";

    let minor_folder = root.record_schema(
        "minor",
        &[
            ("1.0", "struct Item { old_name: u8 }"),
            ("1.1", "struct Item { old_name: u8, label: string = \"\" }"),
        ],
    );
    let one_data = minor_folder.join(".history/1.data");
    let stdout_one = StdoutCapture::run(test_name, &[(data_file_env, one_data.as_os_str())]);
    let one_bytes = std::fs::read(&one_data).expect("read 1.data");
    let one_major = MajorData::parse(&one_data, &one_bytes).expect("parse 1.data");
    let hash = one_major.files[0].lock.expect("1.0 is locked").hash;
    let locked_header = format!("# 1.0 model, locked {hash:08x}, encoding 1");
    let one_lines: Vec<&str> = stdout_one.lines().collect();

    let pos_10 = one_lines
        .iter()
        .position(|line| *line == locked_header)
        .expect("locked 1.0 header printed");
    let pos_11 = one_lines
        .iter()
        .position(|line| *line == "# 1.1 patch, open, encoding 1")
        .expect("open 1.1 patch header printed");

    assert!(pos_10 < pos_11, "{stdout_one}");
    assert!(one_lines.contains(&"[0,\"Item\",null]"), "{stdout_one}");
    assert!(
        one_lines
            .iter()
            .any(|line| line.starts_with("[3,\"Item.old_name\",")),
        "{stdout_one}"
    );
    assert!(one_lines.contains(&"# footer"), "{stdout_one}");
    assert!(
        !one_lines.iter().any(|line| line.ends_with(" migration")),
        "{stdout_one}"
    );

    let major_folder = root.path().join("major");
    let mut explicit = MigrationResponseTable::default();

    explicit.insert(ResponseSection::Rename, "Item.old_name", "new_name");
    explicit.insert(ResponseSection::Up, "Item.added", "manual");
    explicit.insert(ResponseSection::Down, "conversion", "unavailable");

    let mut major_library = root.library();

    HistoryRecorder::new(&mut major_library)
        .with_responses("2.0", explicit)
        .record::<Schema>(
            &major_folder,
            &[
                ("1.0", "/// Catalog item.\nstruct Item { old_name: u8 }"),
                (
                    "2.0",
                    "/// Catalog item.\nstruct Item { new_name: u8, added: string }",
                ),
            ],
        );

    let two_data = major_folder.join(".history/2.data");
    let stdout_two = StdoutCapture::run(test_name, &[(data_file_env, two_data.as_os_str())]);
    let two_lines: Vec<&str> = stdout_two.lines().collect();

    assert!(
        two_lines.contains(&"# 2.0 model, open, encoding 1"),
        "{stdout_two}"
    );
    assert!(two_lines.contains(&"[0,\"Item\",null]"), "{stdout_two}");
    assert!(
        two_lines
            .iter()
            .any(|line| line.starts_with("[3,\"Item.new_name\",")),
        "{stdout_two}"
    );

    let expected_migration_and_footer = [
        "# 2.0 migration",
        "rename field Item.new_name from old_name",
        "up",
        "  manual Item",
        "down unavailable",
        "# footer",
        "Item:",
        "  /// Catalog item.",
    ];

    assert!(
        two_lines
            .windows(expected_migration_and_footer.len())
            .any(|window| window == expected_migration_and_footer),
        "{stdout_two}"
    );

    let missing_file = minor_folder.join(".history/missing.data");
    let missing_error =
        HistoryRunner::<Schema>::print_records(&missing_file).expect_err("missing data file fails");
    let io_error = std::fs::read(&missing_file).expect_err("missing data file cannot be read");

    assert_eq!(
        missing_error.to_string(),
        format!("{}: {io_error}", missing_file.display())
    );

    let corrupt_file = root.write("corrupt.data", "this is not major data");
    let corrupt_error =
        HistoryRunner::<Schema>::print_records(&corrupt_file).expect_err("corrupt data file fails");

    assert_eq!(
        corrupt_error.to_string(),
        format!(
            "{}: at byte 3: expected the `TDH` header",
            corrupt_file.display()
        )
    );
}
