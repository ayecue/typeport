use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use typedef_schema::{EntryKind, TypeKind};
use typedef_test_support::{GeneratedFixture, PanicMessage, TempRoot};

use crate::support::generated_fixture::{
    CONTENT_ENV, FixtureChild, OUTPUT_PATH_ENV, ROOT_ENV, UNSET_UPDATE_VAR, UPDATE_MODE_ENV,
    UPDATE_VAR,
};

#[test]
fn should_read_custom_source_and_keep_other_fields_across_builder_calls() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let first = root.write("first.schema", "struct First { a: u8 }");
    let second = root.write("second.schema", "struct Second { b: string }");
    let output = root.path().join("generated").join("out.rs");

    std::fs::create_dir_all(output.parent().expect("a parent")).expect("the output folder");
    std::fs::write(&output, "unchanged output").expect("the initial output");

    let fixture =
        GeneratedFixture::with_path("ignored", output.clone(), UNSET_UPDATE_VAR, "test-pkg")
            .with_source(first)
            .with_source(second);

    assert_eq!(fixture.read_source(), "struct Second { b: string }");

    let schema = fixture.read_schema(&[]);

    assert!(schema.find_declaration("Second").is_some());
    assert!(schema.find_declaration("First").is_none());

    fixture.assert_up_to_date("unchanged output");
    assert_eq!(
        std::fs::read_to_string(&output).expect("the output is still readable"),
        "unchanged output"
    );
}

#[test]
fn should_apply_local_renames_to_types_and_fields() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let source_text = "struct Account { login: string, age: u32 }";
    let source = root.write("account.schema", source_text);
    let fixture = GeneratedFixture::with_path(
        "account",
        root.path().join("out.txt"),
        UNSET_UPDATE_VAR,
        "pkg",
    )
    .with_source(source);

    let without_renames = fixture.read_schema(&[]);
    let plain_account = without_renames
        .find_declaration("Account")
        .expect("Account");

    assert_eq!(plain_account.previous_name, None);

    let TypeKind::Struct { fields, .. } = &plain_account.kind else {
        panic!("a struct");
    };

    assert_eq!(fields[0].previous_name, None);

    let renames = [
        (EntryKind::STRUCT, "Account", "LegacyAccount"),
        (EntryKind::FIELD, "Account.login", "user_name"),
    ];
    let renamed = fixture.read_schema(&renames);
    let renamed_account = renamed.find_declaration("Account").expect("Account");

    assert_eq!(
        renamed_account.previous_name.as_deref(),
        Some("LegacyAccount")
    );

    let TypeKind::Struct { fields, .. } = &renamed_account.kind else {
        panic!("a struct");
    };

    assert_eq!(fields[0].name, "login");
    assert_eq!(fields[0].previous_name.as_deref(), Some("user_name"));
    assert_eq!(fields[1].name, "age");
    assert_eq!(fields[1].previous_name, None);

    let fresh = fixture.read_schema(&[]);
    let fresh_account = fresh.find_declaration("Account").expect("Account");

    assert_eq!(fresh_account.previous_name, None);
    assert_eq!(fixture.read_source(), source_text);
}

#[test]
fn should_panic_with_renames_message_for_invalid_renames() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let source = root.write("a.schema", "struct A { x: u8 }\nstruct B { x: u8, y: u8 }");
    let fixture =
        GeneratedFixture::with_path("a", root.path().join("out.txt"), UNSET_UPDATE_VAR, "pkg")
            .with_source(source);

    let missing_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = fixture.read_schema(&[(EntryKind::FIELD, "A.missing", "old_missing")]);
    }))
    .expect_err("missing rename path panics");
    let missing_text = PanicMessage::text(missing_panic.as_ref());

    assert!(
        missing_text.contains("the renames name items of the fixture"),
        "{missing_text}"
    );
    assert!(
        missing_text.contains("the renamed item `A.missing` doesn't exist"),
        "{missing_text}"
    );

    let duplicate_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = fixture.read_schema(&[
            (EntryKind::FIELD, "B.x", "shared_name"),
            (EntryKind::FIELD, "B.y", "shared_name"),
        ]);
    }))
    .expect_err("two renames of the same previous name panic");
    let duplicate_text = PanicMessage::text(duplicate_panic.as_ref());

    assert!(
        duplicate_text.contains("two items are renames of `shared_name`"),
        "{duplicate_text}"
    );
}

#[test]
fn should_compare_output_files_and_panic_with_the_regeneration_command_on_mismatch() {
    let test_name = "generated_fixture::should_compare_output_files_and_panic_with_the_regeneration_command_on_mismatch";

    if let Some(root) = std::env::var_os(ROOT_ENV) {
        let root = PathBuf::from(root);
        let output = root.join("out.rs");

        std::fs::write(&output, "expected\n").expect("write initial output");

        let fixture = GeneratedFixture::with_path("x", output.clone(), UPDATE_VAR, "my-package");

        fixture.assert_up_to_date("expected\n");

        let stale_panic = catch_unwind(AssertUnwindSafe(|| {
            fixture.assert_up_to_date("different\n");
        }))
        .expect_err("stale contents panic");
        let expected_command = format!(
            "{} is out of date; run `{UPDATE_VAR}=1 cargo nextest run -p my-package`",
            output.display()
        );

        assert_eq!(PanicMessage::text(stale_panic.as_ref()), expected_command);
        assert_eq!(
            std::fs::read_to_string(&output).expect("output still readable"),
            "expected\n"
        );

        let missing_output = root.join("missing.rs");
        let missing_fixture =
            GeneratedFixture::with_path("x", missing_output.clone(), UPDATE_VAR, "my-package");

        let expected_missing = format!(
            "{} is out of date; run `{UPDATE_VAR}=1 cargo nextest run -p my-package`",
            missing_output.display()
        );

        for expected in ["", "non-empty"] {
            let missing_panic = catch_unwind(|| missing_fixture.assert_up_to_date(expected))
                .expect_err("missing output fails even for an empty file");

            assert_eq!(PanicMessage::text(missing_panic.as_ref()), expected_missing);
            assert!(!missing_output.exists());
        }

        std::fs::write(&output, [0xff]).expect("write invalid UTF-8");

        let error = std::fs::read_to_string(&output).unwrap_err();
        let unreadable = catch_unwind(|| fixture.assert_up_to_date(""))
            .expect_err("unreadable output reports the read error");

        assert_eq!(
            PanicMessage::text(unreadable.as_ref()),
            format!("{}: {error}", output.display())
        );

        return;
    }

    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let output = FixtureChild::create_command(test_name)
        .env(ROOT_ENV, root.path())
        .env_remove(UPDATE_VAR)
        .output()
        .expect("the child test process runs");

    FixtureChild::assert_success(&output);
    assert_eq!(std::fs::read(root.path().join("out.rs")).unwrap(), [0xff]);
    assert!(!root.path().join("missing.rs").exists());
}

#[test]
fn should_write_output_when_update_variable_is_present() {
    let test_name = "generated_fixture::should_write_output_when_update_variable_is_present";

    if std::env::var_os(UPDATE_MODE_ENV).is_some() {
        let output = std::env::var_os(OUTPUT_PATH_ENV)
            .map(PathBuf::from)
            .expect("the child output path");
        let contents = std::env::var(CONTENT_ENV).expect("the child output contents are passed");
        let fixture =
            GeneratedFixture::with_path("sample", output.clone(), UPDATE_VAR, "child-package");

        fixture.assert_up_to_date(&contents);

        assert_eq!(
            std::fs::read_to_string(&output).expect("the child wrote the output"),
            contents
        );

        return;
    }

    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));
    let stale_output = root.write("stale.rs", "old text");
    let missing_output = root.path().join("new.rs");

    for (output, contents) in [
        (stale_output, "fresh text\n"),
        (missing_output, "created from scratch\n"),
    ] {
        let result = FixtureChild::create_command(test_name)
            .env(UPDATE_MODE_ENV, "1")
            .env(OUTPUT_PATH_ENV, output.as_os_str())
            .env(CONTENT_ENV, contents)
            .env(UPDATE_VAR, "1")
            .output()
            .expect("the child test process runs");

        FixtureChild::assert_success(&result);
        assert_eq!(
            std::fs::read_to_string(&output).expect("the updated output exists"),
            contents
        );
    }

    let bad_parent_output = root.path().join("nonexistent-dir").join("out.rs");
    let failed = FixtureChild::create_command(test_name)
        .env(UPDATE_MODE_ENV, "1")
        .env(OUTPUT_PATH_ENV, bad_parent_output.as_os_str())
        .env(CONTENT_ENV, "never written")
        .env(UPDATE_VAR, "1")
        .output()
        .expect("the child test process runs");

    assert!(
        !failed.status.success(),
        "writing into a missing folder fails"
    );
    assert!(
        String::from_utf8_lossy(&failed.stderr).contains("the generated file is written"),
        "stderr names the write failure: {}",
        String::from_utf8_lossy(&failed.stderr)
    );
    assert!(!bad_parent_output.exists());
}
