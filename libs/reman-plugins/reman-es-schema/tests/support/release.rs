use super::Fixture;

pub const LOCK_FILE: &str = r#"
[languages.schema]
lock = "printf '%s\n' {folders} > locked.txt"
"#;

pub fn create_schemas() -> Fixture {
    let fixture = super::create_fixture();

    fixture
        .write_file("reman.toml", &format!("{}{LOCK_FILE}", Fixture::ROOT_FILE))
        .write_file("schemas/reman.toml", "[workspace]\nlanguage = \"schema\"\n")
        .write_release_record()
        .commit();

    for (name, model) in [
        ("alpha", "// Settings.\n\nuse typedef 1.0;\nuse zeta;\n"),
        ("zeta", "use typedef 1.0;\n"),
    ] {
        fixture
            .write_file(&format!("schemas/{name}/model.schema"), model)
            .write_file(
                &format!("schemas/{name}/.history/1.notes"),
                "# 1.0 (open)\n",
            )
            .write_file(
                &format!("schemas/{name}/reman.toml"),
                "[project]\nkind = \"library\"\n",
            )
            .write_file(
                &format!("schemas/{name}/CHANGELOG.md"),
                &format!("# {name}\n"),
            )
            .write_change_file(name, &[(&format!("schema/{name}"), "patch")], "New.");
    }

    fixture
}
