use reman_es_core::Scope;

use crate::support::{Fixture, create_fixture};

#[test]
fn should_link_a_definition_macro_path_to_its_definition() {
    let fixture = create_fixture();

    fixture
        .write_file(
            ".cargo/config.toml",
            "[env]\nPROTOCOLS = { value = \"protocols\", relative = true, force = true }\n",
        )
        .write_file(
            "protocols/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\n",
        )
        .write_file("protocols/io/model.protocol", "use core 1.0;\n")
        .write_file("protocols/io/.history/1.notes", "# 1.0\n\nno changes\n")
        .write_cargo_workspace("rs")
        .write_crate("rs", "io", &[], Some("library"))
        .write_file(
            "rs/io/src/lib.rs",
            "duplex::include_types!(\"$PROTOCOLS/io\", major = 1);\n",
        );

    let repository = fixture.repository();

    assert_eq!(
        Fixture::format_edges(&repository, Scope::Normal),
        ["rs/io -> duplex/io"]
    );
}

#[test]
fn should_give_the_schemas_of_a_workspace_its_prefix() {
    let fixture = create_fixture();

    fixture
        .write_file(
            "protocols/reman.toml",
            "[workspace]\nlanguage = \"duplex\"\n",
        )
        .write_file("schemas/reman.toml", "[workspace]\nlanguage = \"schema\"\n");

    for folder in ["protocols/io", "protocols/language-server"] {
        fixture
            .write_file(&format!("{folder}/model.protocol"), "use core 1.0;\n")
            .write_file(&format!("{folder}/.history/1.notes"), "# 1.0\n");
    }

    fixture
        .write_file("schemas/language-server/model.schema", "use typedef 1.0;\n")
        .write_file(
            "schemas/language-server/.history/1.notes",
            "# 1.0\n\nno changes\n\n# 1.1 (open)\n",
        );

    let repository = fixture.repository();

    assert_eq!(
        repository
            .nodes
            .iter()
            .map(|node| format!(
                "{} {}",
                node.id,
                node.package.version.as_deref().unwrap_or_default()
            ))
            .collect::<Vec<_>>(),
        [
            "duplex/io 1.0",
            "duplex/language-server 1.0",
            "schema/language-server 1.1"
        ]
    );
}
