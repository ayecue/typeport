use std::ffi::OsStr;
use std::path::PathBuf;

use clap::Parser;
use clap::error::ErrorKind;
use typedef_commands::{FolderOperation, HistoryCommand};
use typedef_schema::{ResponseSection, Version};
use typedef_test_support::TempRoot;

use crate::support::cli::{Cli, RootCli};

#[test]
fn should_convert_each_history_subcommand_into_its_folder_operation() {
    let status = Cli::try_parse_from(["bin", "status", "a", "b"]).expect("status args parse");
    let (operation, folders) = status.command.into_operation().expect("status converts");

    assert!(matches!(operation, FolderOperation::Status));
    assert_eq!(folders, [PathBuf::from("a"), PathBuf::from("b")]);

    let check = Cli::try_parse_from(["bin", "check", "one"]).expect("check args parse");
    let (operation, folders) = check.command.into_operation().expect("check converts");

    assert!(matches!(operation, FolderOperation::Check));
    assert_eq!(folders, [PathBuf::from("one")]);

    let show = Cli::try_parse_from(["bin", "show", "1.data", "2.data"]).expect("show args parse");
    let (operation, folders) = show.command.into_operation().expect("show converts");

    assert!(matches!(operation, FolderOperation::Show));
    assert_eq!(folders, [PathBuf::from("1.data"), PathBuf::from("2.data")]);

    let lock_default = Cli::try_parse_from(["bin", "lock", "d"]).expect("lock parses");
    let (operation, _) = lock_default
        .command
        .into_operation()
        .expect("lock converts");

    assert!(matches!(
        operation,
        FolderOperation::Lock {
            with_imports: false
        }
    ));

    let lock_imports =
        Cli::try_parse_from(["bin", "lock", "--with-imports", "d"]).expect("lock flags parse");
    let (operation, _) = lock_imports
        .command
        .into_operation()
        .expect("lock converts");

    assert!(matches!(
        operation,
        FolderOperation::Lock { with_imports: true }
    ));

    let commit =
        Cli::try_parse_from(["bin", "commit", "--confirmed", "c1", "c2"]).expect("commit parses");
    let (operation, folders) = commit.command.into_operation().expect("commit converts");

    match operation {
        FolderOperation::Commit {
            confirmation,
            responses,
        } => {
            assert!(confirmation.confirm("create?").expect("confirmed"));
            assert!(!confirmation.is_interactive());
            assert_eq!(
                responses.into_responses().find(ResponseSection::Up, "none"),
                None
            );
        }
        other => panic!("expected commit operation, got {other:?}"),
    }

    assert_eq!(folders, [PathBuf::from("c1"), PathBuf::from("c2")]);
}

#[test]
fn should_convert_diff_versions_and_keep_single_folder_path() {
    let command = HistoryCommand::Diff {
        folder: PathBuf::from("models/orders"),
        from: "1.4".to_owned(),
        to: "2.0".to_owned(),
    };
    let (operation, folders) = command.into_operation().expect("valid versions convert");

    match operation {
        FolderOperation::Diff { from, to } => {
            assert_eq!(from, Version::new(1, 4));
            assert_eq!(to, Version::new(2, 0));
        }
        other => panic!("expected diff operation, got {other:?}"),
    }

    assert_eq!(folders, [PathBuf::from("models/orders")]);
}

#[test]
fn should_reject_diff_with_invalid_versions_naming_the_bad_side() {
    let from_bad = HistoryCommand::Diff {
        folder: PathBuf::from("m"),
        from: "not-a-version".to_owned(),
        to: "2.0".to_owned(),
    }
    .into_operation()
    .expect_err("invalid from fails");

    assert_eq!(
        from_bad.to_string(),
        "`not-a-version` isn't a version such as `1.2`"
    );

    let to_bad = HistoryCommand::Diff {
        folder: PathBuf::from("m"),
        from: "1.0".to_owned(),
        to: "3.x".to_owned(),
    }
    .into_operation()
    .expect_err("invalid to fails");

    assert_eq!(to_bad.to_string(), "`3.x` isn't a version such as `1.2`");

    let both_bad = HistoryCommand::Diff {
        folder: PathBuf::from("m"),
        from: "bad-from".to_owned(),
        to: "bad-to".to_owned(),
    }
    .into_operation()
    .expect_err("both invalid fails on from first");

    assert_eq!(
        both_bad.to_string(),
        "`bad-from` isn't a version such as `1.2`"
    );
}

#[test]
fn should_report_specific_clap_error_kinds_for_bad_arguments() {
    for subcommand in ["status", "commit", "lock", "check", "show"] {
        let error = Cli::try_parse_from(["bin", subcommand]).expect_err("missing folder rejected");

        assert_eq!(
            error.kind(),
            ErrorKind::MissingRequiredArgument,
            "{subcommand}: {error}"
        );
    }

    let missing_to =
        Cli::try_parse_from(["bin", "diff", "dir", "1.0"]).expect_err("missing to fails");

    assert_eq!(missing_to.kind(), ErrorKind::MissingRequiredArgument);

    let missing_folder =
        Cli::try_parse_from(["bin", "diff"]).expect_err("diff needs three arguments");

    assert_eq!(missing_folder.kind(), ErrorKind::MissingRequiredArgument);

    let unknown =
        Cli::try_parse_from(["bin", "unknown-subcommand"]).expect_err("unknown subcommand fails");

    assert_eq!(unknown.kind(), ErrorKind::InvalidSubcommand);

    let no_subcommand = Cli::try_parse_from(["bin"]).expect_err("missing subcommand fails");

    assert!(
        matches!(
            no_subcommand.kind(),
            ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        ),
        "{}",
        no_subcommand.kind()
    );

    assert!(Cli::try_parse_from(["bin", "diff", "dir", "1.0", "2.0"]).is_ok());
}

#[test]
fn should_read_response_files_for_commit_and_surface_read_and_parse_errors() {
    crate::support::NonTerminal::run(|| {
        let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
        let good = root.write(
            "responses.toml",
            "[rename]\n\"World.port\" = \"daemon_port\"\n\n[up]\n\"World.x\" = \"manual\"\n\n[down]\n\"conversion\" = \"allow\"\n",
        );
        let parsed = Cli::try_parse_from([
            OsStr::new("bin"),
            OsStr::new("commit"),
            OsStr::new("--responses"),
            good.as_os_str(),
            OsStr::new("m"),
        ])
        .expect("commit with --responses parses");
        let (operation, folders) = parsed
            .command
            .into_operation()
            .expect("good response file converts");

        assert_eq!(folders, [PathBuf::from("m")]);

        match operation {
            FolderOperation::Commit {
                confirmation,
                responses,
            } => {
                assert!(!confirmation.is_interactive());
                assert!(confirmation.confirm("Create 1.0?").is_err());

                let table = responses.into_responses();

                assert_eq!(
                    table.find(ResponseSection::Rename, "World.port"),
                    Some("daemon_port")
                );
                assert_eq!(table.find(ResponseSection::Up, "World.x"), Some("manual"));
                assert_eq!(
                    table.find(ResponseSection::Down, "conversion"),
                    Some("allow")
                );
            }
            other => panic!("expected commit operation, got {other:?}"),
        }

        let missing = root.path().join("missing.toml");
        let missing_error = HistoryCommand::Commit {
            skip_confirmation: false,
            responses: Some(missing.clone()),
            manual: false,
            folders: vec![PathBuf::from("m")],
        }
        .into_operation()
        .expect_err("missing response file fails");
        let io_error = std::fs::read_to_string(&missing).expect_err("missing file cannot be read");

        assert_eq!(
            missing_error.to_string(),
            format!("{}: {io_error}", missing.display())
        );

        for (file, content, expected) in [
            (
                "bad-section.toml",
                "[other]\na = \"b\"\n",
                "`other` is none of the tables `rename`, `up` and `down`",
            ),
            ("non-table.toml", "up = \"scalar\"\n", "`up` is not a table"),
            (
                "non-string.toml",
                "[up]\nitem = 42\n",
                "the response to `item` is not a string",
            ),
        ] {
            let path = root.write(file, content);
            let error = HistoryCommand::Commit {
                skip_confirmation: true,
                responses: Some(path.clone()),
                manual: false,
                folders: vec![],
            }
            .into_operation()
            .expect_err("bad response content fails");

            assert_eq!(error.to_string(), format!("{}: {expected}", path.display()));
        }

        let bad_toml = root.write("bad-toml.toml", "[up\nbroken ===");
        let toml_error = HistoryCommand::Commit {
            skip_confirmation: true,
            responses: Some(bad_toml.clone()),
            manual: false,
            folders: vec![],
        }
        .into_operation()
        .expect_err("invalid TOML fails");
        let prefix = format!("{}: ", bad_toml.display());

        assert!(toml_error.to_string().starts_with(&prefix), "{toml_error}");
    });
}

#[test]
fn should_collect_global_roots_and_build_library_from_explicit_roots_or_parents() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let level_folder = root.record_schema("level", &[("1.0", "struct Limit { a: u8 }")]);
    let app_folder = root.path().join("app");

    let default_cli = RootCli::try_parse_from(["bin"]).expect("no root flags parse");

    assert_eq!(default_cli.roots.roots(), &[] as &[PathBuf]);

    let default_library = default_cli
        .roots
        .create_library(std::slice::from_ref(&app_folder));
    let found = default_library
        .find_folder("level")
        .expect("parent root resolves level");

    assert_eq!(
        found.canonicalize().expect("canonical"),
        level_folder.canonicalize().expect("canonical")
    );

    let explicit_dir = root.path().join("explicit-parent");
    let explicit_cli = RootCli::try_parse_from([
        OsStr::new("bin"),
        OsStr::new("--root"),
        explicit_dir.as_os_str(),
        OsStr::new("--root"),
        root.path().as_os_str(),
    ])
    .expect("global roots parse");

    assert_eq!(
        explicit_cli.roots.roots(),
        [explicit_dir.clone(), root.path().to_path_buf()]
    );

    let explicit_library = explicit_cli.roots.create_library(&[app_folder]);

    assert_eq!(
        explicit_library
            .find_folder("level")
            .expect("second root resolves level")
            .canonicalize()
            .expect("canonical"),
        level_folder.canonicalize().expect("canonical")
    );

    let only_missing_root = RootCli::try_parse_from([
        OsStr::new("bin"),
        OsStr::new("--root"),
        explicit_dir.as_os_str(),
    ])
    .expect("single root parses");

    assert!(
        only_missing_root
            .roots
            .create_library(std::slice::from_ref(&root.path().join("ignored")))
            .find_folder("level")
            .is_none()
    );
}

#[cfg(unix)]
#[test]
fn should_keep_non_utf8_paths_through_clap_and_into_operation() {
    use std::os::unix::ffi::OsStrExt;

    let raw = OsStr::from_bytes(b"models-\xff\xfe");

    let status = Cli::try_parse_from([OsStr::new("bin"), OsStr::new("status"), raw])
        .expect("non-utf8 status folder parses");
    let (operation, folders) = status.command.into_operation().expect("status converts");

    assert!(matches!(operation, FolderOperation::Status));
    assert_eq!(folders, [PathBuf::from(raw)]);

    let show = Cli::try_parse_from([OsStr::new("bin"), OsStr::new("show"), raw])
        .expect("non-utf8 show file parses");
    let (operation, files) = show.command.into_operation().expect("show converts");

    assert!(matches!(operation, FolderOperation::Show));
    assert_eq!(files, [PathBuf::from(raw)]);

    let roots = RootCli::try_parse_from([OsStr::new("bin"), OsStr::new("--root"), raw])
        .expect("non-utf8 root parses");

    assert_eq!(roots.roots.roots(), [PathBuf::from(raw)]);
}
