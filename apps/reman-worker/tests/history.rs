use reman_protocol_client::ecosystem_client::{
    self, ReadPackages, ReadVersionStates, WriteVersions,
};
use reman_schema::reman::{Package, VersionChange, VersionState};

use crate::repository::DefinitionRepository;

impl DefinitionRepository {
    fn read_package(&self, ecosystem: &str, workspace: &str) -> Package {
        self.worker
            .collect::<ecosystem_client::Reman, _, _>(ReadPackages {
                ecosystem: ecosystem.to_owned().into(),
                build_folders: Vec::new().into(),
                workspaces: vec![workspace.to_owned()].into(),
            })
            .unwrap()
            .remove(0)
            .workspace
            .packages
            .remove(0)
    }
}

#[test]
fn should_report_an_open_version_and_the_definitions_it_imports() {
    let repository = DefinitionRepository::start();

    repository
        .write_definition(
            "protocols/report",
            "model.protocol",
            "  use core 1.0; use\tdoctor as report;\n// use ignored;\n\tuse language_server;\n",
            "# 1.0\n\nadds `Report`\n\n# 1.1\n\nstale lock state\n",
        )
        .write_history("protocols/report", 1, 1, true);

    let package = repository.read_package("duplex", "protocols/report");
    let states = repository
        .worker
        .collect::<ecosystem_client::Reman, _, _>(ReadVersionStates {
            ecosystem: "duplex".into(),
            packages: vec![package].into(),
        })
        .unwrap();

    assert_eq!(
        states
            .into_iter()
            .map(|state| state.state)
            .collect::<Vec<_>>(),
        [VersionState {
            open: true,
            imports: vec![
                "core".to_owned(),
                "doctor".to_owned(),
                "language-server".to_owned()
            ],
        }]
    );
}

#[test]
fn should_refuse_to_write_the_version_of_a_definition() {
    let repository = DefinitionRepository::start();

    repository.write_definition(
        "schemas/settings",
        "model.schema",
        "use typedef 1.0;\n",
        "# 1.0\n",
    );

    let package = repository.read_package("schema", "schemas/settings");
    let error = repository
        .worker
        .call::<ecosystem_client::Reman, _, _>(WriteVersions {
            ecosystem: "schema".into(),
            build_folders: Vec::new().into(),
            changes: vec![VersionChange {
                package,
                previous: "1.0".to_owned(),
                version: "1.1".to_owned(),
                workspaces: vec!["schemas/settings".to_owned()],
            }]
            .into(),
            overlay: Vec::new().into(),
        })
        .unwrap_err()
        .to_string();

    assert!(
        error.contains(
            "schemas/settings: a definition's version comes from its history; record 1.1 with `typeport commit` instead"
        ),
        "{error}"
    );
}
