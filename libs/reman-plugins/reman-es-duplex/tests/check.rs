use reman_core::check::Check;

use crate::support::create_fixture;

#[test]
fn should_report_a_definition_named_patch_after_a_new_minor() {
    let fixture = create_fixture();

    fixture
        .write_file(
            "protocols/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\n",
        )
        .write_file("protocols/io/model.protocol", "use core 1.0;\n")
        .write_file("protocols/io/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_file("protocols/io/reman.toml", "[project]\nkind = \"library\"\n")
        .write_file("protocols/io/CHANGELOG.md", "# io\n")
        .write_release_record()
        .commit()
        .write_file(
            "protocols/io/.history/1.notes",
            "# 1.0\n\nno changes\n\n# 1.1\n\nno changes\n",
        )
        .write_change_file("io", &[("io", "patch")], "Keys.");

    let report = Check::run(&fixture.repository(), None).unwrap();

    assert_eq!(
        report.errors,
        ["duplex/io moved 1.0 -> 1.1, a minor change, but is named `patch`"]
    );
}

#[test]
fn should_report_a_project_in_a_development_workspace() {
    let fixture = create_fixture();

    fixture
        .write_file("fixtures/echo/model.protocol", "use core 1.0;\n")
        .write_file("fixtures/echo/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_file("fixtures/ping/model.protocol", "use core 1.0;\n")
        .write_file("fixtures/ping/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_file(
            "fixtures/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\ndevelopment = true\n",
        )
        .write_file(
            "fixtures/echo/reman.toml",
            "[project]\nkind = \"library\"\n",
        )
        .write_file("fixtures/echo/CHANGELOG.md", "# echo\n")
        .write_release_record()
        .commit();

    let report = Check::run(&fixture.repository(), None).unwrap();

    assert_eq!(
        report.errors,
        ["duplex/echo is a [project] in fixtures, a workspace for development only"]
    );
}
