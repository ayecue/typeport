use super::Fixture;

pub const LOCK_FILE: &str = r#"
[languages.duplex]
lock = "printf '%s\n' {folders} >> locked.txt"

[languages.schema]
lock = "printf '%s\n' {folders} >> locked.txt"
"#;

pub fn create_definitions(lock: &str) -> Fixture {
    let fixture = super::create_fixture();

    fixture
        .write_file("reman.toml", &format!("{}{lock}", Fixture::ROOT_FILE))
        .write_file(
            "protocols/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\n",
        );

    for name in ["io", "ping"] {
        fixture
            .write_file(
                &format!("protocols/{name}/model.protocol"),
                "use core 1.0;\n",
            )
            .write_file(
                &format!("protocols/{name}/.history/1.notes"),
                "# 1.0\n\nno changes\n",
            )
            .write_file(
                &format!("protocols/{name}/reman.toml"),
                "[project]\nkind = \"library\"\n",
            )
            .write_file(
                &format!("protocols/{name}/CHANGELOG.md"),
                &format!("# {name}\n"),
            );
    }

    fixture
        .write_release_record()
        .commit()
        .write_file(
            "protocols/io/.history/1.notes",
            "# 1.0\n\nno changes\n\n# 1.1 (open)\n\nadds `Keys`\n",
        )
        .write_change_file("io", &[("io", "minor")], "Keys.")
        .write_change_file("ping", &[("ping", "patch")], "Ping.");

    fixture
}
