use crate::support::{Fixture, create_fixture};

#[test]
fn should_refuse_a_lock_command_without_its_folders() {
    let fixture = create_fixture();

    fixture.write_file(
        "reman.toml",
        &format!(
            "{}[languages.duplex]\nlock = \"lock\"\n",
            Fixture::ROOT_FILE
        ),
    );

    let error = fixture
        .reman()
        .load(fixture.root())
        .err()
        .unwrap()
        .to_string();

    assert_eq!(error, "[languages.duplex]: `lock` needs `{folders}`");
}

#[test]
fn should_give_a_folder_of_protocols_and_schemas_to_duplex_and_a_folder_of_schemas_to_schema() {
    let fixture = create_fixture();

    for (folder, model) in [
        ("fixtures/echo", "model.protocol"),
        ("fixtures/units", "model.schema"),
        ("schemas/settings", "model.schema"),
        ("schemas/deploy", "model.schema"),
    ] {
        fixture
            .write_file(&format!("{folder}/{model}"), "use typedef 1.0;\n")
            .write_file(&format!("{folder}/.history/1.notes"), "# 1.0\n");
    }

    let outcome = reman_core::init::Initializer::run(
        &fixture.reman(),
        fixture.root(),
        &Fixture::create_init_options(&[], &[]),
    )
    .unwrap();
    let language = |folder: &str| {
        outcome
            .edits
            .read(&std::path::Path::new(folder).join("reman.toml"))
            .unwrap()
            .unwrap_or_default()
            .lines()
            .find(|line| line.starts_with("language"))
            .map(str::to_owned)
    };

    assert_eq!(
        [
            language("fixtures"),
            language("fixtures/units"),
            language("schemas")
        ],
        [
            Some("language = \"duplex\"".to_owned()),
            None,
            Some("language = \"schema\"".to_owned())
        ]
    );
}
