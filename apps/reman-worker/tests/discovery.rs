use crate::support::repository::DefinitionRepository;

#[test]
fn should_give_a_folder_with_a_protocol_to_duplex_and_a_folder_of_schemas_to_schema() {
    let repository = DefinitionRepository::start();

    repository
        .write_definition(
            "fixtures/echo",
            "model.protocol",
            "use core 1.0;\n",
            "# 1.0\n",
        )
        .write_definition(
            "fixtures/units",
            "model.schema",
            "use typedef 1.0;\n",
            "# 1.0\n",
        )
        .write_definition(
            "schemas/settings",
            "model.schema",
            "use typedef 1.0;\n",
            "# 1.0\n",
        )
        .write_definition(
            "schemas/deploy",
            "model.schema",
            "use typedef 1.0;\n",
            "# 1.0\n",
        );

    assert_eq!(repository.find_workspaces("duplex"), ["fixtures"]);
    assert_eq!(repository.find_workspaces("schema"), ["schemas"]);
}

#[test]
fn should_read_the_version_of_each_definition_from_the_newest_major_of_its_history() {
    let repository = DefinitionRepository::start();

    repository
        .write_definition(
            "schemas/deploy",
            "model.schema",
            "use typedef 1.0;\n",
            "# 1.0\n",
        )
        .write_definition(
            "schemas/settings",
            "model.schema",
            "use typedef 1.0;\n",
            "# 1.0\n",
        )
        .write_history("schemas/settings", 2, 1, true)
        .write(
            "schemas/settings/.history/2.notes",
            "# 2.0\n\nremoves `Theme`\n\n# 2.9\n\nstale notes\n",
        );

    assert_eq!(
        repository.read_packages("schema", "schemas"),
        ["deploy schemas/deploy 1.0", "settings schemas/settings 2.1"]
    );
}

#[test]
fn should_read_a_workspace_that_is_one_definition() {
    let repository = DefinitionRepository::start();

    repository.write_definition(
        "libs/duplex/core",
        "model.schema",
        "use typedef 1.0;\n",
        "# 1.0\n\nadds `Frame`\n",
    );

    assert_eq!(
        repository.read_packages("duplex", "libs/duplex/core"),
        ["core libs/duplex/core 1.0"]
    );
}
