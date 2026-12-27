use typedef_commands::{CommandError, Confirmation};
use typedef_schema::{DefinitionHistory, HistoryFolder, MajorData, Schema, SchemaLibrary};
use typedef_test_support::TempRoot;

#[test]
fn should_auto_confirm_and_skip_interactivity_when_skip_confirmation_is_set() {
    let confirmation = Confirmation::new(true);

    assert!(!confirmation.is_interactive());
    assert!(confirmation.confirm("Create 2.0?").unwrap_or(false));
    assert!(confirmation.confirm("anything").unwrap_or(false));
}

#[test]
fn should_require_confirmed_flag_without_a_terminal_on_stdin() {
    crate::support::NonTerminal::run(|| {
        let confirmation = Confirmation::new(false);

        assert!(!confirmation.is_interactive());

        let error = confirmation
            .confirm("Create 1.0?")
            .expect_err("non-terminal stdin requires --confirmed");

        assert_eq!(
            error.to_string(),
            "Create 1.0? Without a terminal, run the command again with `--confirmed`."
        );
    });
}

#[test]
fn should_format_command_errors_and_report_no_source() {
    let custom = CommandError::new("custom failure");

    assert_eq!(custom.to_string(), "custom failure");
    assert!(std::error::Error::source(&custom).is_none());
}

#[test]
fn should_convert_history_file_errors_with_specific_messages() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let folder = root.path().join("model");

    let unexpected_path = root.write("model/.history/unexpected.txt", "not a history file");
    let history_file_error =
        HistoryFolder::load(&folder).expect_err("unknown file in .history fails to load");
    let converted: CommandError = history_file_error.into();

    assert_eq!(
        converted.to_string(),
        format!(
            "{}: expected a name such as `1.data` or `1.notes`",
            unexpected_path.display()
        )
    );
    assert!(std::error::Error::source(&converted).is_none());

    let data_path = folder.join("bad.data");
    let data_error = MajorData::parse(&data_path, b"corrupt bytes")
        .expect_err("corrupt major data bytes fail to parse");
    let converted_data: CommandError = data_error.into();

    assert_eq!(
        converted_data.to_string(),
        format!(
            "{}: at byte 3: expected the `TDH` header",
            data_path.display()
        )
    );
    assert!(std::error::Error::source(&converted_data).is_none());
}

#[test]
fn should_convert_history_errors_with_specific_messages() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let model_path = root.path().join("model.schema");
    let load_error = DefinitionHistory::<Schema>::load(root.path(), &mut SchemaLibrary::default())
        .expect_err("folder without a model file fails to load");
    let io_error = std::fs::read_to_string(&model_path).expect_err("model file is missing");

    let converted: CommandError = load_error.into();

    assert_eq!(
        converted.to_string(),
        format!("{}: {io_error}", model_path.display())
    );
    assert!(std::error::Error::source(&converted).is_none());
}
